//! HTTPS in the program itself, through the TLS RetroAchievements already brings (ureq and
//! rustls, with Mozilla's roots built in): for a handheld whose own curl cannot be counted on,
//! the Miyoo A30's, to look for an update and fetch it.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use crate::label_sync::{Http, SOFTNAME};

/// The most a page asked for is read: a release's description, its page, a SHA-256.
const PAGE_CAP: u64 = 8 * 1024 * 1024;

fn agent(read_s: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(read_s))
        .user_agent(SOFTNAME)
        .build()
}

/// `Http` without curl.
pub struct Https;

impl Http for Https {
    fn get(&mut self, url: &str) -> Option<(u16, Vec<u8>)> {
        let response = match agent(60).get(url).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(e) => {
                eprintln!("omega-zero: https: {e}");
                return None;
            }
        };
        let status = response.status();
        let mut body = Vec::new();
        response
            .into_reader()
            .take(PAGE_CAP)
            .read_to_end(&mut body)
            .ok()?;
        Some((status, body))
    }
}

/// Fetches `url` into `to`, as `emellie-slot --download URL FILE` does for the updater, which
/// watches the file grow: true once it is whole.
pub fn download(url: &str, to: &Path) -> bool {
    let response = match agent(120).get(url).call() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("omega-zero: download {url}: {e}");
            return false;
        }
    };
    let mut file = match std::fs::File::create(to) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("omega-zero: download {}: {e}", to.display());
            return false;
        }
    };
    match std::io::copy(&mut response.into_reader(), &mut file) {
        Ok(_) => file.sync_all().is_ok(),
        Err(e) => {
            eprintln!("omega-zero: download {url}: {e}");
            false
        }
    }
}
