//! Syncthing: switched on and off by Network's SYNCTHING row, which is there only when the card
//! has the program, and its panel, opened by Y on that row: where to point a computer's browser
//! to pair it, and the login to do it with.

use crate::app::App;
use crate::screens::info::InfoView;
use crate::syncthing::{short_id, GUI_PORT, GUI_USER};
use crate::wifi::Status;

const TITLE: &str = "SYNCTHING";

/// What the panel shows: the web address and login of Syncthing on this handheld.
///
/// `password` and `id` are None until Syncthing has made the first and told the second.
pub fn view(on: bool, status: &Status, password: Option<String>, id: Option<String>) -> InfoView {
    if !on {
        return InfoView::note(TITLE, "Turn Syncthing on first.");
    }
    if !status.joined() {
        return InfoView::note(TITLE, "Join a Wi-Fi network first.");
    }
    let Some(ip) = &status.ip else {
        return InfoView::note(TITLE, "Waiting for an address…");
    };
    let waiting = || "WAITING".to_string();
    InfoView {
        title: TITLE,
        lines: vec![
            ("WEB", format!("{ip}:{GUI_PORT}")),
            ("USER", GUI_USER.to_string()),
            ("PASSWORD", password.unwrap_or_else(waiting)),
            ("ID", id.map_or_else(waiting, |id| short_id(&id))),
        ],
        note: "Saves and resume states",
    }
}

impl App {
    /// Syncthing is switched on.
    pub fn syncthing_on(&self) -> bool {
        self.state.syncthing
    }

    /// Syncthing on or off for Network's row, or None when the card has no Syncthing and the
    /// row is not shown.
    pub(crate) fn sync_row(&self) -> Option<bool> {
        self.syncthing.present().then_some(self.state.syncthing)
    }

    /// Switches Syncthing on or off, and the card remembers. It starts, stops or freezes at the
    /// next tick, as the menus and the network allow.
    pub(crate) fn set_syncthing(&mut self, on: bool) {
        if self.state.syncthing != on {
            self.state.syncthing = on;
            self.persist();
        }
    }

    /// Puts `daemon` in place of the system's, and attaches it to the card.
    pub fn set_syncthing_daemon(&mut self, daemon: Box<dyn crate::syncthing::SyncDaemon>) {
        self.syncthing = crate::syncthing::Syncthing::new(daemon);
        if let Some(root) = self.root.clone() {
            self.syncthing.attach(&root);
        }
    }

    /// What the Syncthing panel shows.
    pub(crate) fn syncthing_view(&self) -> InfoView {
        view(
            self.state.syncthing,
            self.wifi.status(),
            self.syncthing.password(),
            self.syncthing.id(),
        )
    }
}
