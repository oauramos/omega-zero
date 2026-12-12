#!/bin/sh
# The shim System/pico8.sh preloads under PICO-8 (sdl-sensor-shim.c), built for this machine and
# laid under a stand-in SDL (test/fake-sdl.c): its blue light filter warms each frame in the
# frontend's hours, through the renderer and through the window's surface, leaves alone the
# renderer and the pixels the game drew, and warms nothing outside its hours or when it is off;
# and the shoulders and triggers are PICO-8's O and X, polled or as events; and PICO-8's sound is
# scaled by the level its volume keys write.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fail() {
	echo "test-shim: $*" >&2
	exit 1
}

cc -shared -fPIC -O2 -Wall -Wextra -Werror -o "$TMP/libshim.so" "$here/sdl-sensor-shim.c" -ldl
cc -shared -fPIC -o "$TMP/libfakesdl.so" "$here/test/fake-sdl.c"
cc -o "$TMP/draw" "$here/test/draw.c" -L"$TMP" -lfakesdl -Wl,-rpath,"$TMP"
cc -o "$TMP/press" "$here/test/press.c" -L"$TMP" -lfakesdl -Wl,-rpath,"$TMP"
cc -o "$TMP/play" "$here/test/play.c" -L"$TMP" -lfakesdl -Wl,-rpath,"$TMP"

# The zone whose clock reads `hour` now, in minutes from UTC, as the frontend keeps it
zone_at() {
	echo $(((($1 - $(date -u +%-H) + 36) % 24 - 12) * 60))
}

draw() {
	PICO8_BLUE_FILTER="$1" LD_PRELOAD="$TMP/libshim.so" "$TMP/draw"
}

# --- in its hours: warmed both ways, the game's own left as it drew them
out="$(draw "18 6 $(zone_at 23) 256 225 191")"
echo "$out" | grep -qx 'fill all blend=4 colour=255,224,190,255' \
	|| fail "the renderer's frame was not multiplied by the filter: [$out]"
echo "$out" | grep -qx 'present blend=1 colour=1,2,3,4' \
	|| fail "the renderer was not left as the game set it: [$out]"
[ "$(echo "$out" | grep -c '^shown ffffe0be 0080705f$')" = 2 ] \
	|| fail "the surface was not warmed once a frame: [$out]"
echo "$out" | grep -qx 'kept ffffffff 00808080' || fail "the game's pixels were left warmed: [$out]"

# --- a schedule within one day, in it
out="$(draw "9 17 $(zone_at 12) 256 225 191")"
echo "$out" | grep -q '^fill all' || fail "a daytime schedule did not warm at noon: [$out]"

# --- outside its hours, and with no filter at all: nothing warmed
for filter in "18 6 $(zone_at 12) 256 225 191" "9 17 $(zone_at 20) 256 225 191" "" "junk"; do
	out="$(draw "$filter")"
	echo "$out" | grep -q '^fill' && fail "[$filter] warmed the renderer: [$out]"
	echo "$out" | grep -qx 'shown ffffffff 00808080' || fail "[$filter] warmed the surface: [$out]"
done

# --- the pad: L1 and R2 O (a, 0), R1 and L2 X (b, 1), held with A or alone
out="$(LD_PRELOAD="$TMP/libshim.so" "$TMP/press")"
want='down 0 pad=3 at=1
up 0 pad=3 at=4
down 1 pad=3 at=5
up 1 pad=3 at=7
down 1 pad=3 at=8
up 1 pad=3 at=9
down 0 pad=3 at=10
up 0 pad=3 at=11
down 6 pad=3 at=12
axis 0 -500
event 300
held b0: O=1 X=0
held b1: O=0 X=1
held b9: O=1 X=0
held b10: O=0 X=1
held b2: O=0 X=0
held a4: O=0 X=1
held a5: O=1 X=0
held b3: b3=1'
[ "$out" = "$want" ] || fail "the shoulders and triggers are not O and X:
$out"

# --- the volume: whole with no file, then each level the file holds as the level's square (55
# is 0.3025), none at 0, and the level kept while the file has none
level="$TMP/level"
out="$(for l in none 100 55 0 junk 30; do
	case "$l" in none) ;; junk) echo junk > "$level" ;; *) echo "$l" > "$level" ;; esac
	echo play
	sleep 0.1
done | PICO8_VOLUME_FILE="$level" LD_PRELOAD="$TMP/libshim.so" "$TMP/play" 2>&1)"
want='pico8 shim: sound in format 0x8010, its volume in software
played 10000 -10000
played 10000 -10000
played 3024 -3025
played 0 0
played 0 0
played 899 -900'
[ "$out" = "$want" ] || fail "PICO-8's sound was not scaled by the level:
$out"
# no file named: whole
out="$(echo play | LD_PRELOAD="$TMP/libshim.so" "$TMP/play" 2>/dev/null)"
[ "$out" = "played 10000 -10000" ] || fail "with no volume file, the sound was not whole: [$out]"

echo "test-shim: ok"
