#!/bin/sh
# Emellie Slot as the Miyoo A30's whole system, started by .tmp_update/updater: the handheld
# made ready, then Emellie Slot, again whenever it leaves. One that cannot stay up turns the A30
# off (its log says why), rather than leave the card to the stock launcher.
SD=/mnt/SDCARD
export OMEGA_ROOT="$SD/Emellie"
SYS="$OMEGA_ROOT/System"
LOG="$OMEGA_ROOT/a30.log"
# every thread allocates from the one heap, as on the H700 (launch_frontend.sh)
export MALLOC_ARENA_MAX=1
# ponytail: audio queue every 300 presents, to chase the PS1 noise; drop once found
export OMEGA_TRACE=1

log() { echo "$(date '+%H:%M:%S') $*" >> "$LOG"; }

: > "$LOG"
log "boot, $(cut -d' ' -f1 /proc/uptime) s since power on"
# emellie-slot marks its first frame in /run (omega-power trace_first_frame)
mkdir -p /run
(sleep 30; log "first frame at $(cat /run/boot-first-frame 2>/dev/null) s") &

# ponytail: one look at how the stock firmware boots, to find its LOADING screen; drop once read
STOCK="$OMEGA_ROOT/stock-boot"
[ -d "$STOCK" ] || {
	mkdir -p "$STOCK"
	cp /etc/inittab /etc/init.d/* /usr/miyoo/bin/*.sh "$STOCK/" 2>/dev/null
	ls -lR /usr/miyoo /etc/init.d > "$STOCK/ls.txt" 2>&1
	ps > "$STOCK/ps.txt"
}
[ -f "$STOCK/clock.txt" ] || cat /sys/devices/system/clocksource/clocksource0/available_clocksource \
	/sys/devices/system/clocksource/clocksource0/current_clocksource > "$STOCK/clock.txt" 2>&1
[ -f "$STOCK/loading.data.tgz" ] || {
	cp /usr/miyoo/res/loading.data.tgz "$STOCK/"
	for f in virtual_size bits_per_pixel stride; do
		echo "$f $(cat /sys/class/graphics/fb0/$f)"
	done > "$STOCK/fb.txt"
}

# the stock launcher, which would otherwise kill this script, and its USB file sharing
killall -9 main 2>/dev/null
killall MtpDaemon 2>/dev/null
# the face buttons in the order the keys are read
echo L,L2,R,R2,X,A,B,Y > /sys/module/gpio_keys_polled/parameters/button_config

# the CPU: the stock ondemand governor up to 1.344 GHz, held there (spruceOS's performance mode)
# only while a core that needs it is loaded
CPU=/sys/devices/system/cpu
GOV=$CPU/cpu0/cpufreq/scaling_governor
for c in 1 2 3; do echo 1 > $CPU/cpu$c/online; done
echo 1344000 > $CPU/cpu0/cpufreq/scaling_max_freq
# ponytail: polls the loaded cores every 2 s; a hook in emellie-slot when a core loads if this lags
(
	while sleep 2; do
		pid=$(pidof emellie-slot)
		if [ -n "$pid" ] && grep -qE '(mgba|armgba|pcsx_rearmed|snes9x|mednafen_supafaust)_libretro' \
			/proc/$pid/maps 2>/dev/null; then
			gov=performance
		else
			gov=ondemand
		fi
		[ "$(cat $GOV)" = "$gov" ] || { echo $gov > $GOV; log "cpu $gov"; }
	done
) &

# the codec: its DAC inputs on (sleep leaves them off) and the softvol all the way, Emellie Slot
# turning its own volume in its sound
amixer -q cset name='DACL Mixer AIF1DA0L Switch' on
amixer -q cset name='DACR Mixer AIF1DA0R Switch' on
amixer -q set 'Soft Volume Master' 255

# the keys are read off their own input device and the stick off its serial line, both by
# emellie-slot itself (input/uart_stick.rs)

fails=0
while :; do
	started=$(date +%s)
	log "emellie-slot starts at $(cut -d' ' -f1 /proc/uptime) s"
	"$SYS/emellie-slot" > "$OMEGA_ROOT/emellie-slot.log" 2>&1
	status=$?
	log "emellie-slot left, status $status"
	if [ $(($(date +%s) - started)) -lt 10 ]; then
		fails=$((fails + 1))
	else
		fails=0
	fi
	if [ "$fails" -ge 3 ]; then
		log "three quick falls, off"
		sync
		poweroff
		# poweroff returns while the system goes down: the firmware must not start this again
		while :; do sleep 60; done
	fi
	sleep 1
done
