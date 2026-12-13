//! The Update screen, opened with A on About: the version installed, the latest release, and a
//! row that checks for one or installs it.
//!
//! It is a lone panel as Labels is: INSTALLED, LATEST and the row A presses, then two lines
//! saying how a check or an install stands. A release found at boot is told with a toast, and
//! Settings' ABOUT row names it. (Settings has no room for a row of its own: GENERAL is full.)
//!
//! On BaseOS three more rows follow for BaseOS itself: BASEOS, BASEOS LATEST and its own row
//! to press, Up and Down going between the two rows A presses, the notes saying how the one
//! picked stands. A BaseOS update is fetched to the card and the handheld restarts, BaseOS
//! installing it as it starts (`crate::baseos_update`).

use omega_input::{Action, Btn};
use omega_power::Charge;
use omega_ui::kit::palette::Palette;
use omega_ui::kit::panel::panel_face;
use omega_ui::kit::row::panel_height;
use omega_ui::{Draw, UndoFace};

use crate::app::{App, Phase};
use crate::baseos_update::{BaseState, BaseUpdates};
use crate::list_view::{ListView, RowLabel, RowValue, ViewRow};
use crate::nav::Dir;
use crate::screens::lone::{hold, notes, notes_height, rows_height, Lone, NOTE_GAP};
use crate::update::{Fail, UpdateState, Updates};

/// How wide the panel is, in art pixels: as wide as Labels'.
pub const WIDTH: u32 = 280;

pub const TITLE: &str = "UPDATE";

/// The note lines the panel keeps room for, so it holds still as an install goes on.
pub const NOTE_LINES: usize = 2;

/// The row A presses, the panel's third.
pub const ACTION_ROW: usize = 2;

/// BaseOS's row A presses, the panel's sixth, on BaseOS.
pub const BASE_ACTION_ROW: usize = 5;

/// Below this charge, off the charger, an install is not started: the handheld must not go
/// flat with half a System/ on the card.
pub const MIN_BATTERY: u8 = 30;

const MB: u64 = 1024 * 1024;

/// What the Update screen shows of `updates`, `online` saying whether a network is joined and
/// `power_ok` whether the battery will see an install through, off BaseOS.
pub fn update_view(updates: &Updates, online: bool, power_ok: bool) -> ListView {
    update_view_with(updates, &BaseUpdates::none(), 0, online, power_ok)
}

/// What the Update screen shows of `updates` and of BaseOS's `base`, `row` the one of the two
/// picked: 0 Emellie Slot's, 1 BaseOS's. Off BaseOS, Emellie Slot's rows alone.
pub fn update_view_with(
    updates: &Updates,
    base: &BaseUpdates,
    row: usize,
    online: bool,
    power_ok: bool,
) -> ListView {
    let mut view = slot_view(updates, online, power_ok);
    let Some(installed) = base.installed() else {
        return view;
    };
    // one update at a time: Emellie Slot's waits while BaseOS's comes down
    if base.installing() || base.ready() {
        view.rows[ACTION_ROW].dim = true;
    }
    let others_busy = updates.installing() || updates.ready();
    let state = base.state();
    let latest = match state {
        BaseState::Unknown => RowValue::Said("-"),
        BaseState::Checking => RowValue::Said("Checking"),
        BaseState::UpToDate => RowValue::Name(installed.version.shown()),
        BaseState::Available(r)
        | BaseState::Verifying(r)
        | BaseState::Downloading { release: r, .. } => RowValue::Name(r.version.shown()),
        BaseState::Ready(v) => RowValue::Name(v.shown()),
        BaseState::Failed { release, .. } => match release {
            Some(r) => RowValue::Name(r.version.shown()),
            None => RowValue::Said("-"),
        },
    };
    let installs = base_installs(base);
    let action = if installs || base.installing() || base.ready() {
        "Install BaseOS"
    } else {
        "Check BaseOS"
    };
    let can_press =
        online && !base.busy() && !base.ready() && !others_busy && (!installs || power_ok);
    view.rows.extend([
        ViewRow {
            label: RowLabel::Setting("BaseOS"),
            value: Some(RowValue::Name(installed.version.shown())),
            dim: true,
        },
        ViewRow {
            label: RowLabel::Setting("BaseOS Latest"),
            value: Some(latest),
            dim: true,
        },
        ViewRow {
            label: RowLabel::Setting(action),
            value: None,
            dim: !can_press,
        },
    ]);
    // with two rows to press the one picked is always lit, dim where it cannot be pressed
    if row == 1 {
        view.lit = Some(BASE_ACTION_ROW);
        view.status = base_status(base, online, power_ok);
    } else {
        view.lit = Some(ACTION_ROW);
    }
    view
}

/// A BaseOS release is found, or failed to come down, for A to fetch.
fn base_installs(base: &BaseUpdates) -> bool {
    matches!(
        base.state(),
        BaseState::Available(_)
            | BaseState::Failed {
                release: Some(_),
                ..
            }
    )
}

fn base_status(base: &BaseUpdates, online: bool, power_ok: bool) -> Vec<String> {
    let lines = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
    match base.state() {
        BaseState::Unknown | BaseState::UpToDate if !online => {
            lines("Join a Wi-Fi network", "to look for updates.")
        }
        BaseState::Unknown => lines("Press A to look for", "a new BaseOS."),
        BaseState::Checking => lines("Asking GitHub for", "the latest BaseOS..."),
        BaseState::UpToDate => lines("This is the latest", "BaseOS."),
        BaseState::Available(r) if !power_ok => vec![
            format!("BaseOS {} is out.", r.version.shown()),
            format!("Charge to {MIN_BATTERY}% or plug in."),
        ],
        BaseState::Available(r) => vec![
            format!("BaseOS {} is out.", r.version.shown()),
            "A fetches it and restarts.".to_string(),
        ],
        BaseState::Downloading { got, total, .. } => downloading(*got, *total),
        BaseState::Verifying(_) => lines("Checking the download...", ""),
        BaseState::Ready(v) => vec![
            "Restarting: BaseOS installs".to_string(),
            format!("{} as it starts.", v.shown()),
        ],
        BaseState::Failed { fail, .. } => lines(why(*fail), "Press A to try again."),
    }
}

fn downloading(got: u64, total: u64) -> Vec<String> {
    let first = match (got * 100).checked_div(total) {
        Some(pct) => format!("Downloading {}%", pct.min(100)),
        None => "Downloading".to_string(),
    };
    let size = match total {
        0 => format!("{} MB", got / MB),
        total => format!("{} of {} MB", got / MB, total.div_ceil(MB)),
    };
    vec![first, size]
}

fn why(fail: Fail) -> &'static str {
    match fail {
        Fail::Unreachable => "GitHub could not be reached.",
        Fail::Download => "The download did not finish.",
        Fail::Corrupt => "The download was damaged.",
        Fail::Unpack => "It would not unpack.",
        Fail::Stopped => "Stopped.",
    }
}

/// Emellie Slot's own three rows.
fn slot_view(updates: &Updates, online: bool, power_ok: bool) -> ListView {
    let state = updates.state();
    let latest = match state {
        UpdateState::Unknown => RowValue::Said("-"),
        UpdateState::Checking => RowValue::Said("Checking"),
        UpdateState::UpToDate => RowValue::Name(updates.installed().tag().to_uppercase()),
        UpdateState::Available(r)
        | UpdateState::Verifying(r)
        | UpdateState::Unpacking(r)
        | UpdateState::Downloading { release: r, .. } => {
            RowValue::Name(r.version.tag().to_uppercase())
        }
        UpdateState::Ready(v) => RowValue::Name(v.tag().to_uppercase()),
        UpdateState::Failed { release, .. } => match release {
            Some(r) => RowValue::Name(r.version.tag().to_uppercase()),
            None => RowValue::Said("-"),
        },
    };
    let installs = matches!(
        state,
        UpdateState::Available(_)
            | UpdateState::Failed {
                release: Some(_),
                ..
            }
    );
    let action = if installs || updates.installing() || updates.ready() {
        "Install Update"
    } else {
        "Check for Update"
    };
    let can_press = online && !updates.busy() && !updates.ready() && (!installs || power_ok);
    let rows = vec![
        ViewRow {
            label: RowLabel::Setting("Installed"),
            value: Some(RowValue::Name(updates.installed().tag().to_uppercase())),
            dim: true,
        },
        ViewRow {
            label: RowLabel::Setting("Latest"),
            value: Some(latest),
            dim: true,
        },
        ViewRow {
            label: RowLabel::Setting(action),
            value: None,
            dim: !can_press,
        },
    ];
    ListView {
        rows,
        lit: can_press.then_some(ACTION_ROW),
        status: status(updates, online, power_ok),
        legend: Vec::new(),
    }
}

fn status(updates: &Updates, online: bool, power_ok: bool) -> Vec<String> {
    let lines = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
    match updates.state() {
        UpdateState::Unknown | UpdateState::UpToDate if !online => {
            lines("Join a Wi-Fi network", "to look for updates.")
        }
        UpdateState::Unknown => lines("Press A to look for", "a new release."),
        UpdateState::Checking => lines("Asking GitHub for", "the latest release..."),
        UpdateState::UpToDate => lines("This is the latest", "release."),
        UpdateState::Available(r) if !power_ok => vec![
            format!("{} is out.", r.version.tag()),
            format!("Charge to {MIN_BATTERY}% or plug in."),
        ],
        UpdateState::Available(r) => vec![
            format!("{} is out. A installs it.", r.version.tag()),
            r.notes.clone(),
        ],
        UpdateState::Downloading { got, total, .. } => downloading(*got, *total),
        UpdateState::Verifying(_) => lines("Checking the download...", ""),
        UpdateState::Unpacking(_) => lines("Unpacking...", "Keep the handheld on."),
        UpdateState::Ready(v) => vec![format!("Restarting into {}", v.tag()), String::new()],
        UpdateState::Failed { fail, .. } => lines(why(*fail), "Press A to try again."),
    }
}

/// The UPDATE panel holding `view`'s rows and its notes under them, in `pal`.
pub fn update_face(view: &ListView, pal: &Palette) -> UndoFace {
    let rows = rows_height(view.rows.len());
    let content = rows + notes_height(NOTE_LINES);
    let mut panel = panel_face(WIDTH, panel_height(content), TITLE, true, pal);
    hold(&mut panel, &view.rows, view.lit, pal);
    let shown = &view.status[..view.status.len().min(NOTE_LINES)];
    notes(&mut panel, shown, rows + NOTE_GAP, pal);
    panel.face
}

impl App {
    /// The battery will see an install through: on the charger, or charged enough.
    pub(crate) fn power_ok_for_update(&self) -> bool {
        match self.battery {
            Some(b) => {
                matches!(b.charge, Charge::Charging | Charge::Full) || b.percent >= MIN_BATTERY
            }
            None => true,
        }
    }

    fn shown_update_view(&self) -> ListView {
        update_view_with(
            &self.updates,
            &self.base_updates,
            self.update_row,
            self.online(),
            self.power_ok_for_update(),
        )
    }

    /// An install of either is under way or waiting: the screen is kept until it is done.
    fn update_holds_screen(&self) -> bool {
        self.updates.installing()
            || self.updates.ready()
            || self.base_updates.installing()
            || self.base_updates.ready()
    }

    pub(crate) fn update_input(&mut self, action: Action) {
        match action {
            // Up and Down go between Emellie Slot's row and BaseOS's, where there is BaseOS
            Action::GbaDown(Btn::Up | Btn::Down) if self.base_updates.installed().is_some() => {
                self.update_row = 1 - self.update_row.min(1);
            }
            Action::GbaDown(Btn::A) => {
                let view = self.shown_update_view();
                let pressable = view.lit.is_some_and(|i| !view.rows[i].dim);
                if !pressable {
                    return self.refuse();
                }
                if view.lit == Some(BASE_ACTION_ROW) {
                    if base_installs(&self.base_updates) {
                        self.base_updates.install();
                    } else {
                        self.base_updates.check();
                    }
                    return;
                }
                if self.updates.available().is_some()
                    || matches!(
                        self.updates.state(),
                        UpdateState::Failed {
                            release: Some(_),
                            ..
                        }
                    )
                {
                    self.updates.install();
                } else {
                    self.updates.check();
                }
            }
            // an install keeps the screen until it is done: half a System/ is no place to leave
            Action::GbaDown(Btn::B) if !self.update_holds_screen() => {
                self.go(Phase::About, Dir::Back)
            }
            _ => {}
        }
    }

    /// Opens Update from About; opened with nothing known yet, it looks at once.
    pub(crate) fn open_update(&mut self) {
        if self.online()
            && matches!(
                self.updates.state(),
                UpdateState::Unknown | UpdateState::Failed { release: None, .. }
            )
        {
            self.updates.check();
        }
        if self.online()
            && matches!(
                self.base_updates.state(),
                BaseState::Unknown | BaseState::Failed { release: None, .. }
            )
        {
            self.base_updates.check();
        }
        self.update_row = 0;
        self.go(Phase::Update, Dir::Deeper);
    }

    /// The Update screen's list, while it is open.
    pub fn update_view(&self) -> Option<ListView> {
        match &self.phase {
            Phase::Update => Some(self.shown_update_view()),
            _ => None,
        }
    }

    pub fn set_update_panel(&mut self, panel: Lone) {
        self.update_panel = Some(panel);
    }

    pub(crate) fn draw_update(&self, out: &mut Vec<Draw>) {
        if let Some(panel) = &self.update_panel {
            panel.draw(out);
        }
    }

    /// The updates' news, each tick: a newer release found told with a toast, and an install
    /// that is ready leaving Emellie Slot for `launch_frontend.sh` to put it in place.
    pub(crate) fn take_updates(&mut self) {
        self.updates.tick();
        self.base_updates.tick();
        // BaseOS's update is on the card, whole: BaseOS installs it as the handheld starts
        if self.base_updates.ready() && !self.shutting_down() {
            eprintln!(
                "omega-zero: baseos update: on the card, restarting for BaseOS to install it"
            );
            self.persist();
            self.begin_restart();
        }
        if self.updates.take_news().is_some() {
            self.hud.toast(omega_ui::Toast::UpdateAvailable, self.now());
        }
        // the check at boot, once a network is joined, unless a game was put straight back in
        if self.update_check_due && self.online() && !self.in_a_game() {
            self.update_check_due = false;
            self.updates.check();
        }
    }

    /// A game is going in, in the handheld, or coming out: no time to ask GitHub anything.
    fn in_a_game(&self) -> bool {
        matches!(
            self.phase,
            Phase::Inserting { .. }
                | Phase::Playing { .. }
                | Phase::Ejecting { .. }
                | Phase::Polaroids { .. }
                | Phase::Doze { .. }
        )
    }

    /// An update is unpacked and waiting: Emellie Slot is to leave, its saves settled.
    pub fn update_ready(&self) -> bool {
        self.updates.ready()
    }

    /// Settles everything to the card before Emellie Slot leaves for an update.
    pub fn leave_for_update(&mut self) {
        self.syncthing.stop();
        self.settle_saves();
        self.persist();
    }
}
