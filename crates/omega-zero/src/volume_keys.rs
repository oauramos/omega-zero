//! VOL+ and VOL- while a port plays, `omega-zero --volume-keys CARD`: `System/ports.sh` runs it
//! beside the port and stops it after. A port plays straight to the sound card, past omega-zero's
//! own volume, so the keys step the card's `lineout volume` instead, as spruceOS does, from the
//! level omega-zero was at and in its steps; each step is kept in the card's state, so omega-zero
//! comes back at it. ports.sh gives the control back the level it had.
//!
//! `System/pico8.sh` runs it as `--volume-keys CARD --menu-quits PID --power-off FILE`, a game
//! that has none of the handheld's own keys: PICO-8, process PID. With MENU held a second the
//! helper ends it, and itself, as MENU held leaves DSperate; with POWER held two seconds it writes
//! FILE and ends it, and launch_frontend.sh switches the handheld off, as after DSperate; SELECT
//! with up or down steps the panel's light through `System/brightness.sh`, as in DSperate. With
//! `--volume-file FILE`, as pico8.sh runs it, the volume keys never touch the sound card, which
//! stays at its top: the level, 0 to 100, is written to FILE, and pico8.sh's shim scales PICO-8's
//! sound by it as omega-zero scales its own (the level's square). For a port they step the card
//! by percent.
//!
//! With `--suspends PID`, as pico8.sh and ports.sh run it, closing the lid or a quick tap of
//! POWER suspends the game, as the frontend dozes: process PID and every process under it are
//! stopped, its sound muted (a stopped game would leave it playing its last sound over and
//! over): the card's for a port, the shim's level for PICO-8; and the panel darkened; opening the lid or pressing POWER wakes it, the light and the
//! volume back as they are kept. The lid is the switch the pad's nodes report it on, or the SP's
//! hinge, polled as the frontend polls it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use omega_input::Btn;
use omega_store::{read_app_state, write_app_state, AppState, VOLUME_MAX};

use crate::app::VOLUME_STEP;
use crate::input::evdev::{
    code_to_btn, decode, is_mirror, pick_devices, Hat, EVENT_BYTES, EV_ABS, EV_KEY, EV_SW, SW_LID,
};
use omega_input::RawEvent;

/// The sound card's own volume on the H700 handhelds.
pub const CONTROL: &str = "lineout volume";

const GPIO: &str = "/sys/kernel/debug/gpio";

/// How long MENU is held to leave, with `--menu-quits`: as long as it is in DSperate.
pub const MENU_HOLD: Duration = Duration::from_secs(1);

/// How long POWER is held to switch the handheld off, with a game: as long as in DSperate.
pub const POWER_HOLD: Duration = Duration::from_secs(2);

/// How often the SP's hinge is read, as the frontend reads it.
const LID_POLL: Duration = Duration::from_millis(150);

/// How long a suspend waits, with `--volume-file`, for the shim to hear the level go to 0
/// before the game is stopped: the shim reads the file every 40 ms of sound.
const SOFT_MUTE_WAIT: Duration = Duration::from_millis(120);

/// Where a level goes: the sound card's own volume, by percent, for a port; a file a game's
/// shim reads, the card left alone, with `--volume-file`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Output {
    Card,
    File(PathBuf),
}

/// The game the helper looks after, `--menu-quits PID`, and the file it writes, `--power-off
/// FILE`, when POWER held ends the game to switch the handheld off.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub pid: u32,
    pub power_off: Option<PathBuf>,
}

/// A key the helper hears: a press of a volume key; MENU, POWER or SELECT going down or up; up
/// (true) or down pressed on the d-pad; the lid shut (true) or opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Volume(Btn),
    Menu(bool),
    Power(bool),
    Select(bool),
    Dpad(bool),
    Lid(bool),
}

/// The level after `key`, a volume key, in omega-zero's steps.
pub fn stepped(level: u8, key: Btn) -> u8 {
    match key {
        Btn::VolUp => level.saturating_add(VOLUME_STEP).min(VOLUME_MAX),
        Btn::VolDown => level.saturating_sub(VOLUME_STEP),
        _ => level,
    }
}

/// The level `state` plays at, through the headphones or the speaker: none when muted.
pub fn level_of(state: &AppState, headphones: bool) -> u8 {
    match headphones {
        true if state.muted_hp => 0,
        true => state.volume_hp,
        false if state.muted => 0,
        false => state.volume,
    }
}

/// `state` at `level` through the headphones or the speaker, unmuted, as a key leaves it.
pub fn set_level(state: &mut AppState, headphones: bool, level: u8) {
    if headphones {
        state.volume_hp = level;
        state.muted_hp = false;
    } else {
        state.volume = level;
        state.muted = false;
    }
}

fn headphones() -> bool {
    std::fs::read_to_string(GPIO).is_ok_and(|g| omega_power::headphones_in(&g))
}

/// Puts the sound at `level`: the card's volume at `level` percent, or the level written to the
/// shim's file. What was set, for the log.
fn apply(level: u8, out: &Output) -> String {
    match out {
        Output::Card => {
            let value = format!("{level}%");
            let set = Command::new("amixer")
                .args(["-q", "sset", CONTROL, &value])
                .status();
            if !set.is_ok_and(|s| s.success()) {
                eprintln!("omega-zero: volume keys: amixer could not set {CONTROL} to {value}");
            }
            format!("{CONTROL} {value}")
        }
        Output::File(file) => {
            if let Err(e) = std::fs::write(file, format!("{level}\n")) {
                eprintln!("omega-zero: volume keys: {}: {e}", file.display());
            }
            format!("software {level}")
        }
    }
}

/// The panel's light a step up or down, as SELECT with up or down steps it in DSperate.
fn step_light(root: &Path, up: bool) {
    let way = if up { "up" } else { "down" };
    let ran = Command::new("sh")
        .arg(root.join("System/brightness.sh"))
        .arg(way)
        .env("OMEGA_ROOT", root)
        .status();
    eprintln!("omega-zero: volume keys: SELECT+{way}, brightness.sh {ran:?}");
}

/// Ends the game, process `pid`.
fn end(pid: u32) {
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

/// Each process and its parent, from `/proc/PID/stat`.
fn processes() -> Vec<(u32, u32)> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            Some((pid, parent_in(&stat)?))
        })
        .collect()
}

/// The parent in a `/proc/PID/stat` line: the second field after the name, which is in
/// brackets and may hold spaces and brackets of its own.
pub fn parent_in(stat: &str) -> Option<u32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// `pid` and every process under it among `procs` (each with its parent), parents before their
/// children, but for `me`.
pub fn family(pid: u32, procs: &[(u32, u32)], me: u32) -> Vec<u32> {
    let mut out = vec![pid];
    let mut at = 0;
    while at < out.len() {
        let parent = out[at];
        let mut children: Vec<u32> = procs
            .iter()
            .filter(|&&(child, p)| p == parent && child != parent && !out.contains(&child))
            .map(|&(child, _)| child)
            .collect();
        children.sort_unstable();
        out.extend(children);
        at += 1;
    }
    out.retain(|&p| p != me);
    out
}

/// Sends `signal` to `pids`, in their order.
fn signal(signal: &str, pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    let ran = Command::new("kill")
        .arg(format!("-{signal}"))
        .args(pids.iter().map(u32::to_string))
        .status();
    if !ran.as_ref().is_ok_and(|s| s.success()) {
        eprintln!("omega-zero: volume keys: kill -{signal} {pids:?}: {ran:?}");
    }
}

/// The panel dark, or lit again at the kept step, through `System/brightness.sh`.
fn light(root: &Path, on: bool) {
    let _ = Command::new("sh")
        .arg(root.join("System/brightness.sh"))
        .arg(if on { "on" } else { "off" })
        .env("OMEGA_ROOT", root)
        .status();
}

/// Suspends the game, process `pid` and all under it: the sound muted, the panel dark, the
/// processes stopped. The processes it stopped.
fn suspend(root: &Path, pid: u32, out: &Output, why: &str) -> Vec<u32> {
    let pids = family(pid, &processes(), std::process::id());
    apply(0, out);
    if matches!(out, Output::File(_)) {
        std::thread::sleep(SOFT_MUTE_WAIT);
    }
    light(root, false);
    signal("STOP", &pids);
    eprintln!("omega-zero: volume keys: {why}, suspended {pids:?}");
    pids
}

/// Wakes the processes `suspend` stopped, children first, the panel lit and the sound back at
/// `level`.
fn wake(root: &Path, pids: &[u32], level: u8, out: &Output, why: &str) {
    let mut order = pids.to_vec();
    order.reverse();
    signal("CONT", &order);
    light(root, true);
    let value = apply(level, out);
    eprintln!("omega-zero: volume keys: {why}, woke {pids:?}, {value}");
}

/// The SP's hinge, read every [`LID_POLL`]: the lid shut or opened, as it changes.
fn watch_hinge(hinge: PathBuf, keys: mpsc::Sender<Key>) {
    std::thread::spawn(move || {
        let mut was = None;
        loop {
            let shut = match std::fs::read_to_string(&hinge).as_deref().map(str::trim) {
                Ok("0") => Some(true),
                Ok("1") => Some(false),
                _ => None,
            };
            if let Some(shut) = shut.filter(|&s| was != Some(s)) {
                // an open lid at the start is no news
                if (was.is_some() || shut) && keys.send(Key::Lid(shut)).is_err() {
                    return;
                }
                was = Some(shut);
            }
            std::thread::sleep(LID_POLL);
        }
    });
}

/// The volume keys until killed; with `game`, until MENU is held [`MENU_HOLD`] or POWER
/// [`POWER_HOLD`], which end the game too; with `suspends`, the lid and a tap of POWER suspend
/// and wake that process and all under it.
pub fn run(root: &Path, game: Option<Game>, suspends: Option<u32>, out: Output) {
    let mut state = read_app_state(root);
    let mut level = level_of(&state, headphones());
    let sys = Path::new("/sys/class/input");
    let mut nodes = pick_devices(Path::new("/dev/input"), sys);
    // a pad mirroring the keys (spruceOS's MIYOO Pad1 on the Miyoo A30) would press each key twice
    nodes.retain(|node| !is_mirror(sys, node));
    let value = apply(level, &out);
    eprintln!("omega-zero: volume keys: {value} (level {level}), listening on {nodes:?}");
    let (keys, pressed) = mpsc::channel();
    if suspends.is_some() {
        if let Some(hinge) = crate::input::find_hall(Path::new(crate::input::PSY)) {
            watch_hinge(hinge, keys.clone());
        }
    }
    for node in nodes {
        let keys = keys.clone();
        let game = game.is_some();
        let power = game || suspends.is_some();
        std::thread::spawn(move || {
            let Ok(mut file) = std::fs::File::open(&node) else {
                return;
            };
            let mut hat = Hat::default();
            let mut packet = [0u8; EVENT_BYTES];
            while file.read_exact(&mut packet).is_ok() {
                let Some(ev) = decode(&packet) else {
                    continue;
                };
                let key = match ev.kind {
                    // a press, and the repeats of one held; the others going down and up
                    EV_KEY => match code_to_btn(ev.code) {
                        Some(key @ (Btn::VolUp | Btn::VolDown)) if ev.value != 0 => {
                            Key::Volume(key)
                        }
                        Some(Btn::Menu) if game && ev.value != 2 => Key::Menu(ev.value == 1),
                        Some(Btn::Power) if power && ev.value != 2 => Key::Power(ev.value == 1),
                        Some(Btn::Select) if game && ev.value != 2 => Key::Select(ev.value == 1),
                        _ => continue,
                    },
                    EV_SW if power && ev.code == SW_LID => Key::Lid(ev.value != 0),
                    EV_ABS if game => {
                        let up = hat
                            .feed_as(ev, false)
                            .into_iter()
                            .find_map(|raw| match raw {
                                RawEvent::Down(Btn::Up) => Some(true),
                                RawEvent::Down(Btn::Down) => Some(false),
                                _ => None,
                            });
                        match up {
                            Some(up) => Key::Dpad(up),
                            None => continue,
                        }
                    }
                    _ => continue,
                };
                if keys.send(key).is_err() {
                    return;
                }
            }
        });
    }
    drop(keys);
    let mut menu_down: Option<Instant> = None;
    let mut power_down: Option<Instant> = None;
    let mut select = false;
    // the processes suspended, while they are; and whether POWER's press woke them, so its
    // letting go suspends nothing
    let mut asleep: Option<Vec<u32>> = None;
    let mut woke_on_press = false;
    loop {
        let due = [
            menu_down.map(|t| t + MENU_HOLD),
            power_down
                .filter(|_| game.is_some())
                .map(|t| t + POWER_HOLD),
        ]
        .into_iter()
        .flatten()
        .min();
        let key = match due {
            Some(due) => {
                let left = due.saturating_duration_since(Instant::now());
                match pressed.recv_timeout(left) {
                    Ok(key) => key,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let Some(game) = &game else { return };
                        let now = Instant::now();
                        if power_down.is_some_and(|t| now >= t + POWER_HOLD) {
                            eprintln!(
                                "omega-zero: volume keys: POWER held, ending {} to switch off",
                                game.pid
                            );
                            if let Some(flag) = &game.power_off {
                                if let Err(e) = std::fs::write(flag, b"") {
                                    eprintln!("omega-zero: volume keys: {}: {e}", flag.display());
                                }
                            }
                        } else {
                            eprintln!("omega-zero: volume keys: MENU held, ending {}", game.pid);
                        }
                        end(game.pid);
                        return;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            None => match pressed.recv() {
                Ok(key) => key,
                Err(_) => return,
            },
        };
        // suspended, the game wakes to the lid opening or POWER, and nothing else is heard
        if let Some(pids) = &asleep {
            let why = match key {
                Key::Lid(false) => "lid opened",
                Key::Power(true) => {
                    woke_on_press = true;
                    "POWER pressed"
                }
                _ => continue,
            };
            wake(root, pids, level, &out, why);
            asleep = None;
            continue;
        }
        let key = match key {
            Key::Lid(shut) => {
                if let (true, Some(pid)) = (shut, suspends) {
                    menu_down = None;
                    power_down = None;
                    asleep = Some(suspend(root, pid, &out, "lid shut"));
                }
                continue;
            }
            Key::Menu(true) => {
                menu_down.get_or_insert_with(Instant::now);
                continue;
            }
            Key::Menu(false) => {
                menu_down = None;
                continue;
            }
            Key::Power(true) => {
                power_down.get_or_insert_with(Instant::now);
                continue;
            }
            Key::Power(false) => {
                let tapped = power_down.take().is_some_and(|t| t.elapsed() < POWER_HOLD);
                if std::mem::take(&mut woke_on_press) {
                    continue;
                }
                if let (true, Some(pid)) = (tapped, suspends) {
                    menu_down = None;
                    asleep = Some(suspend(root, pid, &out, "POWER tapped"));
                }
                continue;
            }
            Key::Select(down) => {
                select = down;
                continue;
            }
            Key::Dpad(up) => {
                if select {
                    step_light(root, up);
                }
                continue;
            }
            Key::Volume(key) => key,
        };
        let phones = headphones();
        level = stepped(level_of(&state, phones), key);
        let value = apply(level, &out);
        eprintln!(
            "omega-zero: volume keys: {key:?} -> level {level}, {value} ({})",
            if phones { "headphones" } else { "speaker" }
        );
        set_level(&mut state, phones, level);
        if let Err(e) = write_app_state(root, &state) {
            eprintln!("omega-zero: volume keys: state: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_step_as_omega_zero_does_within_its_range() {
        assert_eq!(stepped(60, Btn::VolUp), 65);
        assert_eq!(stepped(60, Btn::VolDown), 55);
        assert_eq!(stepped(98, Btn::VolUp), VOLUME_MAX);
        assert_eq!(stepped(3, Btn::VolDown), 0);
        assert_eq!(stepped(60, Btn::A), 60);
    }

    #[test]
    fn the_level_is_the_speakers_or_the_headphones_and_none_muted() {
        let mut state = AppState {
            volume: 40,
            volume_hp: 20,
            ..AppState::default()
        };
        assert_eq!(level_of(&state, false), 40);
        assert_eq!(level_of(&state, true), 20);
        state.muted = true;
        assert_eq!(level_of(&state, false), 0);
        assert_eq!(level_of(&state, true), 20);
    }

    /// With `--volume-file`, a level is written for the shim and the card is left alone.
    #[test]
    fn a_software_level_is_written_to_the_file() {
        let dir = std::env::temp_dir().join(format!("volume-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("level");
        assert_eq!(apply(55, &Output::File(file.clone())), "software 55");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "55\n");
        assert_eq!(apply(0, &Output::File(file.clone())), "software 0");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "0\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stat_lines_parent_is_read_past_a_name_with_spaces_and_brackets() {
        assert_eq!(parent_in("1234 (pico8_64) S 99 1234 1234 0"), Some(99));
        assert_eq!(parent_in("77 (my (odd) game) R 5 77 77"), Some(5));
        assert_eq!(parent_in("garbage"), None);
    }

    #[test]
    fn the_family_is_the_game_and_all_under_it_parents_first_but_the_helper() {
        // 10 the script, 11 the helper beside the game, 12 the game, 13 and 14 its children,
        // 15 a grandchild, 20 someone else's
        let procs = [
            (10, 1),
            (11, 10),
            (12, 10),
            (13, 12),
            (14, 12),
            (15, 14),
            (20, 1),
        ];
        assert_eq!(family(10, &procs, 11), vec![10, 12, 13, 14, 15]);
        assert_eq!(family(12, &procs, 11), vec![12, 13, 14, 15]);
        assert_eq!(family(15, &procs, 11), vec![15]);
        assert_eq!(family(99, &procs, 11), vec![99]);
    }

    #[test]
    fn a_key_unmutes_what_it_sets_and_leaves_the_other() {
        let mut state = AppState {
            volume: 40,
            volume_hp: 20,
            muted: true,
            muted_hp: true,
            ..AppState::default()
        };
        set_level(&mut state, false, 5);
        assert_eq!((state.volume, state.muted), (5, false));
        assert_eq!((state.volume_hp, state.muted_hp), (20, true));
    }
}
