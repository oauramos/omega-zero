use crate::common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use omega_input::{Action, Btn, Millis};
use omega_store::{read_app_state, write_app_state, AppState};
use omega_ui::SettingsRow;
use omega_zero::app::{App, Phase};
use omega_zero::screens::info::{InfoScreen, InfoView};
use omega_zero::syncthing::{SyncDaemon, START_DELAY_MS};
use omega_zero::wifi::{Status, WifiJob, WifiJobs, WifiNews};
use omega_zero::wifi_screen::{Sel, SettingLine};
use tempfile::TempDir;

/// A radio that is on, with whatever network the test says joined.
#[derive(Clone, Default)]
struct Radio(Arc<Mutex<Vec<WifiNews>>>);

impl WifiJobs for Radio {
    fn present(&self) -> bool {
        true
    }

    fn ask(&mut self, job: WifiJob) {
        if job == WifiJob::Up {
            self.0.lock().unwrap().push(WifiNews::Started(true));
        }
    }

    fn news(&mut self) -> Vec<WifiNews> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

#[derive(Default)]
struct Log {
    asked: Vec<&'static str>,
    alive: bool,
    absent: bool,
}

/// A Syncthing that only says what it was asked to do.
#[derive(Clone, Default)]
struct Daemon(Arc<Mutex<Log>>);

impl Daemon {
    fn absent() -> Daemon {
        let d = Daemon::default();
        d.0.lock().unwrap().absent = true;
        d
    }

    fn asked(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.0.lock().unwrap().asked)
    }

    fn ask(&self, what: &'static str) {
        self.0.lock().unwrap().asked.push(what);
    }
}

impl SyncDaemon for Daemon {
    fn attach(&mut self, _root: &Path) {}

    fn present(&self) -> bool {
        !self.0.lock().unwrap().absent
    }

    fn start(&mut self) {
        self.ask("start");
        self.0.lock().unwrap().alive = true;
    }

    fn pause(&mut self) {
        self.ask("pause");
    }

    fn resume(&mut self) {
        self.ask("resume");
    }

    fn stop(&mut self) {
        self.ask("stop");
        self.0.lock().unwrap().alive = false;
    }

    fn alive(&self) -> bool {
        self.0.lock().unwrap().alive
    }

    fn password(&self) -> Option<String> {
        Some("482913".into())
    }

    fn id(&self) -> Option<String> {
        Some("PWVOM4H-F4ZAACM-VPPEZBS".into())
    }
}

struct Rig {
    d: TempDir,
    a: App,
    radio: Radio,
    daemon: Daemon,
    now: Millis,
}

impl Rig {
    /// The app booted with Syncthing on or off and the Syncthing program on the card.
    fn new(on: bool) -> Rig {
        Rig::with(on, Daemon::default())
    }

    fn with(on: bool, daemon: Daemon) -> Rig {
        let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
        write_app_state(
            d.path(),
            &AppState {
                clock_set: true,
                wifi: true,
                syncthing: on,
                ..AppState::default()
            },
        )
        .unwrap();
        let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
        let radio = Radio::default();
        a.set_wifi_jobs(Box::new(radio.clone()));
        a.set_syncthing_daemon(Box::new(daemon.clone()));
        let mut r = Rig {
            d,
            a,
            radio,
            daemon,
            now: 1_000,
        };
        r.tick(16);
        r
    }

    fn press(&mut self, btn: Btn) {
        self.a.apply(Action::GbaDown(btn));
        self.a.apply(Action::GbaUp(btn));
    }

    fn tick(&mut self, ms: Millis) {
        self.now += ms;
        self.a.tick_ms(self.now);
    }

    fn tick_to(&mut self, at: Millis) {
        self.now = at;
        self.a.tick_ms(at);
    }

    fn join(&mut self) {
        self.radio.0.lock().unwrap().push(WifiNews::Status(Status {
            enabled: true,
            state: "COMPLETED".into(),
            ssid: Some(b"Home".to_vec()),
            ip: Some("192.168.1.20".into()),
            rssi: Some(-50),
            mac: Some("e4:5f:01:2a:9c:33".into()),
            hostname: "emellie".into(),
            ntp: true,
            ntp_synced: true,
        }));
        self.tick(16);
        assert!(self.a.wifi().status().joined(), "Wi-Fi did not join");
    }

    fn open_network(&mut self) {
        self.press(Btn::Start);
        while self.a.settings_row() != Some(SettingsRow::Network) {
            self.press(Btn::Down);
        }
        self.press(Btn::A);
        assert!(matches!(self.a.phase(), Phase::Network(_)), "no Network");
    }

    fn open_row(&mut self) {
        self.open_network();
        for _ in 0..5 {
            if matches!(self.a.phase(), Phase::Network(s) if s.sel == Sel::Syncthing) {
                return;
            }
            self.press(Btn::Down);
        }
        panic!("Network has no Syncthing row");
    }

    fn labels(&mut self) -> Vec<&'static str> {
        let view = self.a.network_view().expect("Network is not showing");
        view.settings.into_iter().map(|s| s.label).collect()
    }

    fn row(&mut self) -> SettingLine {
        let view = self.a.network_view().expect("Network is not showing");
        view.settings
            .into_iter()
            .find(|line| line.label == "SYNCTHING")
            .expect("NETWORK has no SYNCTHING row")
    }

    fn panel(&self) -> InfoView {
        self.a.info_view().expect("the panel is not showing")
    }

    fn saved(&self) -> bool {
        read_app_state(self.d.path()).syncthing
    }

    /// Back to the shelf from wherever Settings left it.
    fn to_shelf(&mut self) {
        for _ in 0..4 {
            self.press(Btn::B);
        }
        assert!(
            matches!(self.a.phase(), Phase::Shelf),
            "{:?}",
            self.a.phase()
        );
    }
}

#[test]
fn the_row_comes_after_ssh_and_is_off_unless_switched_on() {
    let mut r = Rig::new(false);
    r.open_row();
    assert_eq!(r.labels(), ["WI-FI", "NETWORK TIME", "SSH", "SYNCTHING"],);
    assert_eq!(
        r.row(),
        SettingLine {
            label: "SYNCTHING",
            value: Some("OFF"),
            carets: true,
            opens: false,
        }
    );
}

#[test]
fn a_card_with_no_syncthing_shows_no_row() {
    let mut r = Rig::with(true, Daemon::absent());
    r.open_network();
    assert_eq!(r.labels(), ["WI-FI", "NETWORK TIME", "SSH"]);
    for _ in 0..6 {
        r.press(Btn::Down);
        assert!(matches!(r.a.phase(), Phase::Network(s) if s.sel != Sel::Syncthing));
    }
    r.tick_to(START_DELAY_MS + 1_000);
    assert!(r.daemon.asked().is_empty(), "started with no program");
}

#[test]
fn left_right_and_a_switch_it_and_the_card_remembers() {
    let mut r = Rig::new(false);
    r.open_row();
    let mut steps = Vec::new();
    for btn in [Btn::Right, Btn::Left, Btn::A, Btn::A] {
        r.press(btn);
        steps.push((r.row().value, r.a.syncthing_on(), r.saved()));
    }
    assert_eq!(
        steps,
        [
            (Some("ON"), true, true),
            (Some("OFF"), false, false),
            (Some("ON"), true, true),
            (Some("OFF"), false, false),
        ]
    );
}

#[test]
fn y_opens_the_panel_without_switching_and_b_comes_back_to_the_row() {
    let mut r = Rig::new(true);
    r.open_row();
    r.press(Btn::Y);
    assert!(
        matches!(r.a.phase(), Phase::Info(InfoScreen::Syncthing)),
        "{:?}",
        r.a.phase()
    );
    assert!(r.a.syncthing_on());
    r.press(Btn::B);
    assert!(matches!(r.a.phase(), Phase::Network(s) if s.sel == Sel::Syncthing));
    assert_eq!(r.row().value, Some("ON"));
}

#[test]
fn the_panel_gives_the_address_the_login_and_the_start_of_the_id() {
    let mut r = Rig::new(true);
    r.join();
    r.open_row();
    r.press(Btn::Y);
    let panel = r.panel();
    assert_eq!(panel.title, "SYNCTHING");
    assert_eq!(
        panel.lines,
        [
            ("WEB", "192.168.1.20:8384".to_string()),
            ("USER", "emellie".to_string()),
            ("PASSWORD", "482913".to_string()),
            ("ID", "PWVOM4H".to_string()),
        ]
    );
    assert_eq!(panel.note, "Saves and resume states");
}

#[test]
fn the_panel_says_what_to_do_first() {
    let mut r = Rig::new(false);
    r.open_row();
    r.press(Btn::Y);
    assert_eq!(r.panel().note, "Turn Syncthing on first.");
    assert!(r.panel().lines.is_empty());
    r.press(Btn::B);
    r.press(Btn::A);
    r.press(Btn::Y);
    assert_eq!(r.panel().note, "Join a Wi-Fi network first.");
    assert!(r.panel().lines.is_empty());
}

#[test]
fn it_starts_in_a_menu_with_wi_fi_but_not_before_the_delay() {
    let mut r = Rig::new(true);
    r.join();
    r.tick_to(START_DELAY_MS - 1);
    assert!(r.daemon.asked().is_empty(), "started inside the delay");
    r.tick_to(START_DELAY_MS + 1);
    assert_eq!(r.daemon.asked(), ["start"]);
    r.tick(16);
    assert!(r.daemon.asked().is_empty());
}

#[test]
fn it_never_starts_without_wi_fi_or_while_switched_off() {
    let mut r = Rig::new(true);
    r.tick_to(START_DELAY_MS + 1_000);
    assert!(
        r.daemon.asked().is_empty(),
        "started with no network joined"
    );

    let mut r = Rig::new(false);
    r.join();
    r.tick_to(START_DELAY_MS + 1_000);
    assert!(r.daemon.asked().is_empty(), "started while off");
}

#[test]
fn it_freezes_the_moment_a_game_goes_in_and_goes_on_when_it_is_out() {
    let mut r = Rig::new(true);
    r.join();
    r.tick_to(START_DELAY_MS + 1_000);
    assert_eq!(r.daemon.asked(), ["start"]);

    r.a.apply(Action::Insert);
    r.tick(16);
    assert!(matches!(r.a.phase(), Phase::Inserting { .. }));
    assert_eq!(r.daemon.asked(), ["pause"]);
    r.a.on_core_ready();
    for _ in 0..120 {
        r.a.update(1.0 / 60.0);
    }
    r.tick(16);
    assert!(matches!(r.a.phase(), Phase::Playing { .. }));
    assert!(r.daemon.asked().is_empty(), "stirred in the game");

    r.a.apply(Action::Eject);
    for _ in 0..300 {
        r.a.update(1.0 / 60.0);
        if matches!(r.a.phase(), Phase::Shelf) {
            break;
        }
    }
    r.tick(16);
    assert!(matches!(r.a.phase(), Phase::Shelf), "{:?}", r.a.phase());
    assert_eq!(r.daemon.asked(), ["resume"]);
}

#[test]
fn it_freezes_when_the_handheld_dozes_and_when_wi_fi_goes() {
    let mut r = Rig::new(true);
    r.join();
    r.tick_to(START_DELAY_MS + 1_000);
    r.daemon.asked();

    r.a.apply(Action::LidClose);
    r.tick(16);
    assert!(matches!(r.a.phase(), Phase::Doze { .. }));
    assert_eq!(r.daemon.asked(), ["pause"]);
    r.a.apply(Action::LidOpen);
    r.tick(16);
    assert_eq!(r.daemon.asked(), ["resume"]);

    r.radio
        .0
        .lock()
        .unwrap()
        .push(WifiNews::Status(Status::default()));
    r.tick(16);
    assert!(!r.a.wifi().status().joined());
    assert_eq!(r.daemon.asked(), ["pause"]);
}

#[test]
fn switching_it_off_kills_it_at_once() {
    let mut r = Rig::new(true);
    r.join();
    r.tick_to(START_DELAY_MS + 1_000);
    r.daemon.asked();
    r.open_row();
    r.press(Btn::A);
    r.tick(16);
    assert_eq!(r.daemon.asked(), ["stop"]);
    r.to_shelf();
}

#[test]
fn powering_off_and_restarting_kill_it_without_waiting() {
    for restart in [false, true] {
        let mut r = Rig::new(true);
        r.join();
        r.tick_to(START_DELAY_MS + 1_000);
        r.daemon.asked();
        // the stub platform panics where the real one powers off: Syncthing is killed before
        let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if restart {
                r.a.restart();
            } else {
                r.a.poweroff();
            }
        }));
        assert!(went.is_err(), "the stub platform did not power off");
        assert_eq!(r.daemon.asked(), ["stop"], "restart {restart}");
    }
}

#[test]
fn it_is_frozen_once_the_handheld_is_going_down() {
    let mut r = Rig::new(true);
    r.join();
    r.tick_to(START_DELAY_MS + 1_000);
    r.daemon.asked();
    r.a.apply(Action::PowerHold);
    r.press(Btn::Down);
    r.a.apply(Action::GbaDown(Btn::A));
    assert!(r.a.powering_off());
    r.tick(16);
    assert_eq!(r.daemon.asked(), ["pause"]);
}
