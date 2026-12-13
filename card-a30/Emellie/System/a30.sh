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

# the boot before is kept (an update starts this again: what it said stays in a30.log.1)
[ -f "$LOG" ] && mv -f "$LOG" "$LOG.1"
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

# the CPU: the stock ondemand governor up to 1.344 GHz in the menu, held there (spruceOS's
# performance mode) while any game is loaded: ondemand alone left even the NES slow
CPU=/sys/devices/system/cpu
GOV=$CPU/cpu0/cpufreq/scaling_governor
for c in 1 2 3; do echo 1 > $CPU/cpu$c/online; done
echo 1344000 > $CPU/cpu0/cpufreq/scaling_max_freq
# ponytail: polls the loaded cores every 2 s; a hook in emellie-slot when a core loads if this lags
(
	while sleep 2; do
		pid=$(pidof emellie-slot)
		if [ -n "$pid" ] && grep -q '_libretro\.so' /proc/$pid/maps 2>/dev/null; then
			gov=performance
		else
			gov=ondemand
		fi
		[ "$(cat $GOV)" = "$gov" ] || { echo $gov > $GOV; log "cpu $gov"; }
	done
) &
CPU_WATCH=$!

# the codec: its DAC inputs on (sleep leaves them off) and the softvol all the way, Emellie Slot
# turning its own volume in its sound
amixer -q cset name='DACL Mixer AIF1DA0L Switch' on
amixer -q cset name='DACR Mixer AIF1DA0R Switch' on
amixer -q set 'Soft Volume Master' 255

# Wi-Fi is Emellie Slot's (System/wifi.sh, the H700's, on the firmware's wpa_supplicant and
# wpa_cli as spruceOS drives them; the firmware leaves the RTL8188FU attached): the firmware's
# own wpa_supplicant and udhcpc go, its state is kept in /tmp, and udhcpc gets a script that
# sets the address, route and DNS (in /tmp: the card cannot promise to run one)
/etc/init.d/wpa_supplicant stop 2>/dev/null
killall -9 wpa_supplicant udhcpc 2>/dev/null
export AGS_RUN=/tmp
export AGS_UDHCPC_SCRIPT=/tmp/emellie-udhcpc.sh
cat > "$AGS_UDHCPC_SCRIPT" <<'DHCP'
#!/bin/sh
case "$1" in
bound|renew)
	ifconfig "$interface" "$ip" netmask "${subnet:-255.255.255.0}"
	while route del default 2>/dev/null; do :; done
	for r in $router; do route add default gw "$r" dev "$interface"; done
	: > /tmp/resolv.conf
	for d in $dns; do echo "nameserver $d" >> /tmp/resolv.conf; done
	cp /tmp/resolv.conf /etc/resolv.conf 2>/dev/null
	;;
deconfig)
	ifconfig "$interface" 0.0.0.0
	;;
esac
DHCP
chmod +x "$AGS_UDHCPC_SCRIPT"

# the keys are read off their own input device and the stick off its serial line, both by
# emellie-slot itself (input/uart_stick.rs)

# An update over the air, as launch_frontend.sh does on the H700: Emellie Slot unpacks a
# release's System/ (and the card's .tmp_update/) into .update/ and leaves. Here the System is
# swapped, the old one kept as System.old, and the new a30.sh started. Its first start is a
# trial: an emellie-slot that cannot run or is killed within TRIAL_S puts System.old back.
UPDATE="$OMEGA_ROOT/.update"
TRIAL="$OMEGA_ROOT/.update-trial"
TRIAL_S=30

apply_update() {
	[ -f "$UPDATE/ready" ] || return 0
	if [ ! -f "$UPDATE/System/emellie-slot" ] || [ ! -f "$UPDATE/System/a30.sh" ]; then
		log "update: .update holds no whole System, dropped"
		rm -rf "$UPDATE"
		return 0
	fi
	tag="$(head -n 1 "$UPDATE/ready")"
	log "update: putting $tag in place"
	rm -rf "$OMEGA_ROOT/System.old"
	if ! mv "$SYS" "$OMEGA_ROOT/System.old"; then
		log "update: could not move System aside, staying"
		return 0
	fi
	if ! mv "$UPDATE/System" "$SYS"; then
		mv "$OMEGA_ROOT/System.old" "$SYS"
		log "update: could not move the new System in, staying"
		return 0
	fi
	# the updater and its unzip, which nothing runs now (the updater has handed over to this)
	if [ -f "$UPDATE/.tmp_update/updater" ]; then
		cp -rf "$UPDATE/.tmp_update/." "$SD/.tmp_update/" && log "update: .tmp_update replaced"
	fi
	rm -rf "$UPDATE"
	echo "$tag" > "$TRIAL"
	sync
	kill "$CPU_WATCH" 2>/dev/null
	exec sh "$SYS/a30.sh"
}

# the first start after an update: one that could not run (126, 127) or was killed (128 and
# up) within TRIAL_S puts System.old back and starts it again
judge_trial() {
	[ -f "$TRIAL" ] || return 0
	status="$1" took="$2"
	if [ "$status" -lt 126 ] || [ "$took" -ge "$TRIAL_S" ] || [ ! -d "$OMEGA_ROOT/System.old" ]; then
		log "update: $(cat "$TRIAL") started, kept"
		rm -f "$TRIAL"
		return 0
	fi
	log "update: $(cat "$TRIAL") fell over (status $status after ${took}s), back to the one before"
	rm -rf "$OMEGA_ROOT/System.failed"
	mv "$SYS" "$OMEGA_ROOT/System.failed" && mv "$OMEGA_ROOT/System.old" "$SYS" || return 0
	rm -f "$TRIAL"
	sync
	kill "$CPU_WATCH" 2>/dev/null
	exec sh "$SYS/a30.sh"
}

# a trial still running TRIAL_S in is kept there and then: switched off from the menu, the A30
# goes down from inside emellie-slot, and this script never sees it leave to judge it
if [ -f "$TRIAL" ]; then
	(
		sleep "$TRIAL_S"
		[ -f "$TRIAL" ] || exit 0
		log "update: $(cat "$TRIAL") ran ${TRIAL_S}s, kept"
		rm -f "$TRIAL"
		sync
	) > /dev/null 2>&1 &
fi

apply_update

# A game whose system has an emulator of its own (PICO-8, the DS, a port) is handed over as on
# the H700: emellie-slot writes it here and leaves. Nothing on the A30 runs one yet, so the
# frontend starts again at once with OMEGA_RETURNED set, the game left on its shelf: without
# that it would hand the same game over at every start and the A30 would go off for good.
export OMEGA_HANDOFF=/tmp/omega-handoff
rm -f "$OMEGA_HANDOFF" "$SYS/.handoff"

fails=0
returned=0
while :; do
	started=$(date +%s)
	log "emellie-slot starts at $(cut -d' ' -f1 /proc/uptime) s"
	# the run before is kept, for what went wrong in it
	[ -f "$OMEGA_ROOT/emellie-slot.log" ] && mv -f "$OMEGA_ROOT/emellie-slot.log" "$OMEGA_ROOT/emellie-slot.log.1"
	OMEGA_RETURNED=$returned "$SYS/emellie-slot" > "$OMEGA_ROOT/emellie-slot.log" 2>&1
	status=$?
	log "emellie-slot left, status $status"
	judge_trial "$status" $(($(date +%s) - started))
	apply_update
	returned=0
	if [ -f "$OMEGA_HANDOFF" ]; then
		log "handoff: nothing here runs $(sed -n 's/^platform=//p' "$OMEGA_HANDOFF"), back to the shelf"
		rm -f "$OMEGA_HANDOFF"
		returned=1
		fails=0
		continue
	fi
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
