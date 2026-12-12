#!/bin/sh
# launch_frontend.sh's handoff loop and nds.sh, off-device: omega-zero, DSperate and the dynamic
# loader are stand-ins that note how they were run.
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

fail() {
	echo "$*" >&2
	exit 1
}

setup() {
	rm -rf "$TMP/card" "$TMP/run"
	mkdir -p "$TMP/card/System/dsperate" "$TMP/card/Games/NDS" "$TMP/run"
	cp "$HERE/System/launch_frontend.sh" "$HERE/System/nds.sh" "$HERE/System/pad.sh" "$TMP/card/System/"
	cp "$HERE/System/dsperate/"*.ini "$TMP/card/System/dsperate/"
	printf '#!/bin/sh\nexit 0\n' > "$TMP/card/System/led.sh"
	: > "$TMP/card/Games/NDS/Game (USA).nds"
}

# omega-zero as a script: each start notes OMEGA_RETURNED, and the first STARTS of them each
# write the handoff for the next line of $TMP/handoffs
omega() {
	cat > "$TMP/card/System/emellie-slot" <<-'SH'
		#!/bin/sh
		echo "returned=$OMEGA_RETURNED" >> "$TMP/omega.log"
		n="$(wc -l < "$TMP/omega.log")"
		line="$(sed -n "${n}p" "$TMP/handoffs" 2>/dev/null)"
		[ -n "$line" ] && printf '%b' "$line" > "$OMEGA_HANDOFF"
		exit 0
	SH
}

# amixer: every setting of the sound card noted
printf '#!/bin/sh\necho "$*" >> "$TMP/amixer.log"\n' > "$TMP/amixer"
chmod +x "$TMP/amixer"

launch() {
	TMP="$TMP" OMEGA_ROOT="$TMP/card" AGS_RUN="$TMP/run" AGS_LOADER=sh AGS_AMIXER="$TMP/amixer" \
		AGS_POWEROFF="touch $TMP/poweroff" sh "$TMP/card/System/launch_frontend.sh"
}

# --- no handoff: omega-zero runs once and the script leaves with it
setup
omega
: > "$TMP/handoffs"
rm -f "$TMP/omega.log"
launch || fail "launch_frontend.sh failed with no handoff"
[ "$(cat "$TMP/omega.log")" = "returned=0" ] \
	|| fail "omega-zero did not run once, not returned: [$(cat "$TMP/omega.log")]"

# --- a DS game: nds.sh runs it, then omega-zero starts again, returned
setup
omega
printf '#!/bin/sh\necho "$@" >> "$TMP/nds.log"\nexit 0\n' > "$TMP/card/System/nds.sh"
printf '%s\n' "platform=NDS\\nstem=Game (USA)\\nrom=$TMP/card/Games/NDS/Game (USA).nds\\n" > "$TMP/handoffs"
rm -f "$TMP/omega.log" "$TMP/nds.log"
launch || fail "launch_frontend.sh failed over a handoff"
[ "$(cat "$TMP/nds.log")" = "$TMP/card/Games/NDS/Game (USA).nds" ] \
	|| fail "nds.sh was not run with the game: [$(cat "$TMP/nds.log" 2>/dev/null)]"

# --- held A: the game starts afresh
setup
omega
printf '#!/bin/sh\necho "$@" >> "$TMP/nds.log"\nexit 0\n' > "$TMP/card/System/nds.sh"
printf '%s\n' "platform=NDS\\nrom=/g.nds\\nclean=1\\n" > "$TMP/handoffs"
rm -f "$TMP/omega.log" "$TMP/nds.log"
launch || fail "launch_frontend.sh failed over a clean handoff"
[ "$(cat "$TMP/nds.log")" = "/g.nds --clean" ] \
	|| fail "a clean start did not reach nds.sh: [$(cat "$TMP/nds.log" 2>/dev/null)]"
[ "$(tr '\n' ' ' < "$TMP/omega.log")" = "returned=0 returned=1 " ] \
	|| fail "omega-zero did not start again returned: [$(cat "$TMP/omega.log")]"
[ ! -f "$TMP/run/omega-handoff" ] || fail "the handoff was left behind"

# --- a port: ports.sh runs it, then omega-zero starts again
setup
omega
printf '#!/bin/sh\necho "$@" >> "$TMP/ports.log"\nexit 0\n' > "$TMP/card/System/ports.sh"
printf '#!/bin/sh\necho "$@" >> "$TMP/nds.log"\nexit 0\n' > "$TMP/card/System/nds.sh"
printf '%s\n' "platform=PORTS\nrom=$TMP/card/Games/PORTS/Cave Story.sh\n" \
	"platform=NDS\nrom=$TMP/card/Games/NDS/Game (USA).nds\n" > "$TMP/handoffs"
rm -f "$TMP/omega.log" "$TMP/ports.log" "$TMP/nds.log" "$TMP/amixer.log"
launch || fail "launch_frontend.sh failed over a port"
# the sound card at its top before each start of the frontend: the boot, after the port, the DS
[ "$(grep -cx "\-q sset lineout volume 100%" "$TMP/amixer.log")" = 3 ] \
	|| fail "the sound card was not put at its top before each start: [$(cat "$TMP/amixer.log" 2>/dev/null)]"
[ "$(cat "$TMP/ports.log")" = "$TMP/card/Games/PORTS/Cave Story.sh" ] \
	|| fail "ports.sh was not run with the port: [$(cat "$TMP/ports.log" 2>/dev/null)]"
[ "$(cat "$TMP/nds.log")" = "$TMP/card/Games/NDS/Game (USA).nds" ] \
	|| fail "a DS game after the port did not reach nds.sh alone: [$(cat "$TMP/nds.log" 2>/dev/null)]"
[ "$(tr '\n' ' ' < "$TMP/omega.log")" = "returned=0 returned=1 returned=1 " ] \
	|| fail "omega-zero did not start again after the port: [$(cat "$TMP/omega.log")]"

# --- a PICO-8 cart: pico8.sh runs it, then omega-zero starts again
setup
omega
printf '#!/bin/sh\necho "$@" >> "$TMP/pico8.log"\nexit 0\n' > "$TMP/card/System/pico8.sh"
printf '%s\n' "platform=PICO8\nrom=$TMP/card/Games/PICO8/celeste.p8.png\n" > "$TMP/handoffs"
rm -f "$TMP/omega.log" "$TMP/pico8.log"
launch || fail "launch_frontend.sh failed over a PICO-8 cart"
[ "$(cat "$TMP/pico8.log")" = "$TMP/card/Games/PICO8/celeste.p8.png" ] \
	|| fail "pico8.sh was not run with the cart: [$(cat "$TMP/pico8.log" 2>/dev/null)]"
[ "$(tr '\n' ' ' < "$TMP/omega.log")" = "returned=0 returned=1 " ] \
	|| fail "omega-zero did not start again after PICO-8: [$(cat "$TMP/omega.log")]"

# --- a system nothing runs: omega-zero just starts again
setup
omega
printf '#!/bin/sh\necho "$@" >> "$TMP/nds.log"\n' > "$TMP/card/System/nds.sh"
printf '%s\n' 'platform=N64\nrom=/x.z64\n' > "$TMP/handoffs"
rm -f "$TMP/omega.log" "$TMP/nds.log"
launch || fail "launch_frontend.sh failed over a handoff nothing runs"
[ ! -f "$TMP/nds.log" ] || fail "nds.sh ran for an N64 game"
[ "$(wc -l < "$TMP/omega.log" | tr -d ' ')" = 2 ] || fail "omega-zero did not start again"

# --- a handoff left in RUN from before is not acted on
setup
omega
: > "$TMP/handoffs"
printf 'platform=NDS\nrom=/stale.nds\n' > "$TMP/run/omega-handoff"
printf '#!/bin/sh\necho "$@" >> "$TMP/nds.log"\n' > "$TMP/card/System/nds.sh"
rm -f "$TMP/omega.log" "$TMP/nds.log"
launch || fail "launch_frontend.sh failed over a stale handoff"
[ ! -f "$TMP/nds.log" ] || fail "a stale handoff was acted on"

# --- POWER held in DSperate: nothing starts again, and the handheld is switched off
setup
omega
printf '#!/bin/sh\ntouch "$TMP/run/omega-power-off"\n' > "$TMP/card/System/nds.sh"
printf '%s\n' "platform=NDS\\nrom=/g.nds\\n" > "$TMP/handoffs"
rm -f "$TMP/omega.log" "$TMP/poweroff"
launch || fail "launch_frontend.sh failed over POWER held"
[ -f "$TMP/poweroff" ] || fail "POWER held in DSperate did not switch the handheld off"
[ "$(cat "$TMP/omega.log")" = "returned=0" ] || fail "omega-zero started again over POWER held"
[ ! -f "$TMP/run/omega-power-off" ] || fail "POWER held was left behind for the next boot"

# --- nds.sh: seeds the settings, maps the pad for the model, runs DSperate, restores the governor
setup
mkdir -p "$TMP/cpu"
echo schedutil > "$TMP/cpu/scaling_governor"
printf 'BASEOS_TARGET=rg35xxsp\n' > "$TMP/release"
cat > "$TMP/card/System/dsperate/dsperate" <<-'SH'
	#!/bin/sh
	{
		echo "args=$*"
		echo "map=$SDL_GAMECONTROLLERCONFIG"
		echo "lib=$LD_LIBRARY_PATH"
		echo "gov=$(cat "$CPUDIR/scaling_governor")"
		echo "rotate=${DS_ROTATE:-}"
		echo "volkeys=${DS_VOLUME_KEYS:-}"
		echo "poweroff=${DS_POWER_OFF:-} ${DS_POWER_HOLD_MS:-}"
		echo "steps=${DS_VOLUME_STEP:-}"
		echo "blue=${DS_BLUE_FILTER:-}"
	} > "$TMP/dsperate.log"
	exit 3
SH
chmod +x "$TMP/card/System/dsperate/dsperate"
rom="$TMP/card/Games/NDS/Game (USA).nds"
status=0
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || status=$?
[ "$status" = 3 ] || fail "nds.sh did not leave with DSperate's status: $status"
grep -q "^args=$rom --fullscreen --config $TMP/card/Config/dsperate/nds-nostick.ini " "$TMP/dsperate.log" \
	|| fail "DSperate was not run with the game and the settings: [$(cat "$TMP/dsperate.log")]"
# the frontend's volume, none saved here, its default; the handheld's own keys over the player's
grep -q -- " --volume 60 " "$TMP/dsperate.log" || fail "DSperate did not start at the frontend's volume"
grep -q -- "--set padhotkeys.quit_hold_ms=1000" "$TMP/dsperate.log" \
	|| fail "DSperate was not told a held MENU quits"
grep -qx 'volkeys=1' "$TMP/dsperate.log" || fail "DSperate was not told to read the volume keys"
grep -qx 'poweroff=/run/omega-power-off 2000' "$TMP/dsperate.log" \
	|| fail "DSperate was not told POWER held 2 s switches off: [$(grep poweroff= "$TMP/dsperate.log")]"
grep -q 'lefttrigger:b12,righttrigger:b13' "$TMP/dsperate.log" \
	|| fail "the RG35XX SP's triggers are not b12/b13: [$(grep map= "$TMP/dsperate.log")]"
grep -q 'rightx' "$TMP/dsperate.log" && fail "a pad with no sticks was given a right stick"
# by position: the bottom button (B, b4) is SDL's a, the right one (A, b3) its b
grep -q 'ANBERNIC-keys,a:b4,b:b3,x:b5,y:b6,' "$TMP/dsperate.log" \
	|| fail "the face buttons are not mapped by position: [$(grep map= "$TMP/dsperate.log")]"
grep -q '^map=19000000010000000100000000010000,' "$TMP/dsperate.log" \
	|| fail "SDL_GAMECONTROLLERCONFIG was not set"
grep -qx "lib=$TMP/card/System/dsperate/lib:/usr/lib:/usr/lib/aarch64-linux-gnu" "$TMP/dsperate.log" \
	|| fail "DSperate does not find the mali SDL2 first: [$(grep lib= "$TMP/dsperate.log")]"
grep -qx 'gov=performance' "$TMP/dsperate.log" || fail "DSperate did not run under performance"
grep -qx 'rotate=' "$TMP/dsperate.log" || fail "the RG35XX SP's panel was turned"
[ "$(cat "$TMP/cpu/scaling_governor")" = schedutil ] || fail "the governor was not given back"
grep -qx "saves = $TMP/card/Saves/NDS" "$TMP/card/Config/dsperate/nds-nostick.ini" \
	|| fail "the settings were not seeded with the card's paths"
grep -q '@SD@' "$TMP/card/Config/dsperate/nds-nostick.ini" && fail "a path was left unwritten"
[ -d "$TMP/card/States/NDS" ] || fail "States/NDS was not made"
grep -qx 'blue=' "$TMP/dsperate.log" || fail "the blue light filter was passed with no state saved"

# the blue light filter switched on: its hours, the frontend's zone and its warmth
mkdir -p "$TMP/card/Config"
printf 'cart=\nbrightness=5\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=-300\nblue_filter=1\n' \
	> "$TMP/card/Config/emellie-slot.state"
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
grep -qx 'blue=18 6 -300 256 225 191' "$TMP/dsperate.log" \
	|| fail "DSperate was not given the blue light filter: [$(grep blue= "$TMP/dsperate.log")]"
sed -i 's/^blue_filter=1$/blue_filter=0/' "$TMP/card/Config/emellie-slot.state"
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
grep -qx 'blue=' "$TMP/dsperate.log" || fail "the blue light filter was passed switched off"
rm -f "$TMP/card/Config/emellie-slot.state"

# held A: DSperate's resume is not taken up
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" --clean || true
grep -q "^args=$rom --fullscreen --config $TMP/card/Config/dsperate/nds-nostick.ini --no-autoload " "$TMP/dsperate.log" \
	|| fail "a clean start still resumed: [$(grep args= "$TMP/dsperate.log")]"

# the player's settings are theirs once seeded, but for the hotkeys, which are the card's
sed -i 's/^pause = mod+start$/pause = none/' "$TMP/card/Config/dsperate/nds-nostick.ini"
printf '[net]\nmac_suffix = 1\n' >> "$TMP/card/Config/dsperate/nds-nostick.ini"
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
grep -qx 'mac_suffix = 1' "$TMP/card/Config/dsperate/nds-nostick.ini" || fail "the seeded settings were written over"
grep -qx 'pause = mod+start' "$TMP/card/Config/dsperate/nds-nostick.ini" || fail "a hotkey bound in DSperate's menu stayed"
[ "$(grep -c '^\[padhotkeys\]' "$TMP/card/Config/dsperate/nds-nostick.ini")" = 1 ] || fail "the hotkeys were put in twice"

grep -qx 'stylus_hold = none' "$TMP/card/Config/dsperate/nds-nostick.ini" \
	|| fail "the RG35XX SP's L2 moves the stylus as well as swapping the screens"
grep -q '@PAD@' "$TMP/card/Config/dsperate/nds-nostick.ini" && fail "the pad's stylus was left unwritten"

# the RG CubeXX: two sticks, the right one the pen, its own settings beside the SP's
printf 'BASEOS_TARGET=rgcubexx\n' > "$TMP/release"
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
cube="$TMP/card/Config/dsperate/nds-2stick.ini"
grep -q "^args=$rom --fullscreen --config $cube " "$TMP/dsperate.log" \
	|| fail "the CubeXX did not get settings of its own: [$(grep args= "$TMP/dsperate.log")]"
grep -q 'lefttrigger:b13,righttrigger:b14' "$TMP/dsperate.log" \
	|| fail "the CubeXX's triggers are not b13/b14: [$(grep map= "$TMP/dsperate.log")]"
grep -q 'rightx:a2,righty:a3,rightstick:b15' "$TMP/dsperate.log" \
	|| fail "the CubeXX's right stick is not mapped"
grep -qx 'stylus_axis = right' "$cube" || fail "the CubeXX's pen is not on the right stick"
grep -qx 'stick_dpad = left' "$cube" || fail "the CubeXX's left stick is not a d-pad"
grep -qx "saves = $TMP/card/Saves/NDS" "$cube" || fail "the CubeXX keeps its saves elsewhere"
grep -qx 'mac_suffix = 1' "$TMP/card/Config/dsperate/nds-nostick.ini" || fail "the SP's settings were touched"
grep -qx 'rotate=' "$TMP/dsperate.log" || fail "the CubeXX's square panel was turned"

# one stick: the RG40XX V
printf 'BASEOS_TARGET=rg40xxv\n' > "$TMP/release"
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
grep -qx 'stylus_axis = left' "$TMP/card/Config/dsperate/nds-1stick.ini" \
	|| fail "the RG40XX V's pen is not on its stick"
grep -q 'rightx' "$TMP/dsperate.log" && fail "a pad with one stick was given a right stick"

# the RG28XX's panel stands on its side
printf 'BASEOS_TARGET="rg28xx"\n' > "$TMP/release"
TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" \
	AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
grep -qx 'rotate=270' "$TMP/dsperate.log" || fail "the RG28XX's panel was not turned"

# SELECT with up or down is the light, VOL+/VOL- the volume, in the frontend's steps
grep -qx 'brightness_up = dpup+back' "$cube" && grep -qx 'brightness_down = dpdown+back' "$cube" \
	|| fail "SELECT with up or down is not the panel's light"
grep -qx 'steps=5' "$TMP/dsperate.log" || fail "DSperate does not step the volume as the frontend does"

# no hotkey takes a screenshot; one taken from DSperate's menu goes in Screenshots/NDS
grep -qx 'screenshot = none' "$cube" || fail "a hotkey still takes a screenshot"
grep -q -- "--set paths.screenshots=$TMP/card/Screenshots/NDS" "$TMP/dsperate.log" \
	|| fail "screenshots do not go to Screenshots/NDS"
[ -d "$TMP/card/Screenshots/NDS" ] || fail "Screenshots/NDS was not made"

# the volume: the headphones' with them in, and the level DSperate is left at kept in the state
cat > "$TMP/card/System/dsperate/dsperate" <<-'SH'
	#!/bin/sh
	echo "args=$*" > "$TMP/dsperate.log"
	[ -n "${LEAVE_AT:-}" ] && echo "$LEAVE_AT" > "$DS_VOLUME_OUT"
	exit 0
SH
state="$TMP/card/Config/emellie-slot.state"
printf 'brightness=5\nvolume=40\nvolume_hp=20\nmuted=0\nmuted_hp=1\nwifi=1\n' > "$state"
printf ' 41 ) |Headphone detection  ) in  lo\n' > "$TMP/gpio"
nds() {
	TMP="$TMP" CPUDIR="$TMP/cpu" OMEGA_ROOT="$TMP/card" AGS_LOADER=sh AGS_CPUFREQ="$TMP/cpu" AGS_RUN="$TMP/run" \
		AGS_GPIO="$TMP/gpio" AGS_BASEOS_RELEASE="$TMP/release" sh "$TMP/card/System/nds.sh" "$rom" || true
}
nds
grep -q -- " --volume 40 " "$TMP/dsperate.log" || fail "DSperate did not start at the speaker's volume"
cp "$state" "$TMP/state.before"
cmp -s "$state" "$TMP/state.before" || fail "the state was touched with the volume left alone"
LEAVE_AT=55 nds
grep -qx 'volume=55' "$state" || fail "the volume DSperate was left at was not kept: [$(cat "$state")]"
grep -qx 'wifi=1' "$state" && grep -qx 'volume_hp=20' "$state" || fail "the rest of the state was not kept"
[ ! -f "$TMP/run/omega-ds-volume" ] || fail "DSperate's volume file was left behind"
printf ' 41 ) |Headphone detection  ) in  hi\n' > "$TMP/gpio"
LEAVE_AT=30 nds
grep -q -- " --volume 0 " "$TMP/dsperate.log" || fail "muted headphones did not start DSperate silent"
grep -qx 'volume_hp=30' "$state" && grep -qx 'muted_hp=0' "$state" && grep -qx 'volume=55' "$state" \
	|| fail "the headphones' volume was not kept as theirs: [$(cat "$state")]"

# a game that is not there runs nothing
rm -f "$TMP/dsperate.log"
status=0
OMEGA_ROOT="$TMP/card" AGS_LOADER=sh sh "$TMP/card/System/nds.sh" "$TMP/none.nds" >/dev/null || status=$?
[ "$status" = 2 ] || fail "a missing game did not fail: $status"
[ ! -f "$TMP/dsperate.log" ] || fail "DSperate ran with no game"

echo "test-handoff: ok"
