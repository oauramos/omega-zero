//! BaseOS's own updates, fetched from the UPDATE screen as spruceOS's FirmwareUpdate app does.
//!
//! BaseOS updates itself: a `baseos-<target>-<version>.bosupd` at the root of the card is
//! written to the system slot not in use at the next boot, checked, switched to and deleted
//! (BaseOS's docs/07). So all this does is find the latest BaseOS release for this handheld's
//! target, fetch its `.bosupd` to the card, check it against the release's SHA256SUMS, and
//! restart. A file that did not come down whole is never left under a `.bosupd` name: it is
//! fetched as `.baseos-update.part` and renamed only once its SHA-256 is right.
//!
//! It runs on a thread of its own, as Emellie Slot's own updates do (`crate::update`), and
//! reuses their download, SHA-256 and failures.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use crate::json::Json;
use crate::label_sync::{Curl, Http};
use crate::update::{parse_sha, sha256_file, CardTools, Fail, Tools};

/// The repository BaseOS's releases are on, `owner/name`.
pub const REPO: &str = "pvaibhav/BaseOS";

/// The file a download goes to on the card until its SHA-256 is checked: no `.bosupd`, so
/// BaseOS never takes a half-fetched one.
pub const PART: &str = ".baseos-update.part";

/// The checksums file every release carries, `<sha256>  <file>` a line.
const SUMS: &str = "SHA256SUMS";

/// How often a download in progress says how far it has got.
const PROGRESS_MS: u64 = 250;

/// A BaseOS version, `1.5.5`, its tag `v1.5.5`; `1.2.0-beta.1` is a pre-release of `1.2.0`,
/// older than it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// What follows the `-`, for a pre-release.
    pub pre: Option<String>,
}

impl BaseVersion {
    /// `1.2.3`, `v1.2.3` or `1.2.3-beta.1`.
    pub fn parse(text: &str) -> Option<BaseVersion> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let (number, pre) = match text.split_once('-') {
            Some((n, p)) => (n, Some(p.to_string())),
            None => (text, None),
        };
        let mut parts = number.split('.').map(|p| p.parse::<u32>().ok());
        let version = BaseVersion {
            major: parts.next()??,
            minor: parts.next()??,
            patch: parts.next()??,
            pre,
        };
        parts.next().is_none().then_some(version)
    }

    /// Whether this is newer than `than`: a higher number, or the same number released where
    /// `than` is a pre-release of it. Two pre-releases of one number are not told apart.
    pub fn newer_than(&self, than: &BaseVersion) -> bool {
        let key = |v: &BaseVersion| (v.major, v.minor, v.patch, v.pre.is_none());
        key(self) > key(than)
    }

    /// `1.5.5`, or `1.2.0-beta.1`.
    pub fn shown(&self) -> String {
        match &self.pre {
            Some(pre) => format!("{}.{}.{}-{pre}", self.major, self.minor, self.patch),
            None => format!("{}.{}.{}", self.major, self.minor, self.patch),
        }
    }

    /// The release tag it goes by, `v1.5.5`.
    pub fn tag(&self) -> String {
        format!("v{}", self.shown())
    }
}

/// The BaseOS running, as /etc/baseos-release names it: its build target and its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub target: String,
    pub version: BaseVersion,
}

impl Installed {
    /// The running BaseOS's, None off BaseOS or where it names no target or version.
    pub fn current() -> Option<Installed> {
        let release = omega_power::baseos_release()?;
        Some(Installed {
            target: release.target?,
            version: BaseVersion::parse(&release.version?)?,
        })
    }
}

/// A BaseOS release's update for one target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseRelease {
    pub version: BaseVersion,
    /// The `.bosupd`'s file name, `baseos-<target>-<version>.bosupd`.
    pub name: String,
    pub url: String,
    /// Its size in bytes, as GitHub gives it; 0 when not known.
    pub size: u64,
    pub sums_url: String,
    /// Its SHA-256 as GitHub's API gives it, for a release without a SHA256SUMS.
    pub digest: Option<String>,
}

/// The name of `target`'s update in the release of `version`.
pub fn file_name(target: &str, version: &BaseVersion) -> String {
    format!("baseos-{target}-{}.bosupd", version.shown())
}

pub fn latest_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

/// GitHub's page for the latest release, which redirects to that release's page: not held to
/// the API's 60 asks an hour.
pub fn latest_page_url() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

fn download_url(version: &BaseVersion, name: &str) -> String {
    format!(
        "https://github.com/{REPO}/releases/download/{}/{name}",
        version.tag()
    )
}

/// The release in GitHub's reply about the latest one, as far as `target` goes: None where its
/// tag is no version, or it has no update for `target`.
pub fn parse_release(body: &str, target: &str) -> Option<BaseRelease> {
    let json = Json::parse(body)?;
    let version = BaseVersion::parse(json.get("tag_name")?.text()?)?;
    let prefix = format!("baseos-{target}-");
    let assets = json.get("assets")?.list();
    let asset = assets.iter().find(|a| {
        a.get("name")
            .and_then(Json::text)
            .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".bosupd"))
    })?;
    let name = asset.get("name")?.text()?.to_string();
    let url = asset.get("browser_download_url")?.text()?.to_string();
    let sums_url = assets
        .iter()
        .find(|a| a.get("name").and_then(Json::text) == Some(SUMS))
        .and_then(|a| a.get("browser_download_url")?.text())
        .map(str::to_string)
        .unwrap_or_else(|| download_url(&version, SUMS));
    let digest = asset
        .get("digest")
        .and_then(Json::text)
        .and_then(|d| d.strip_prefix("sha256:"))
        .and_then(parse_sha);
    Some(BaseRelease {
        size: asset.get("size").and_then(Json::count).unwrap_or(0),
        version,
        name,
        url,
        sums_url,
        digest,
    })
}

/// The release the latest release's page names, `body` that page: its tag read off the page's
/// links to it, its files named as BaseOS's build-all.sh names them. Its size is not on it.
pub fn parse_release_page(body: &str, target: &str) -> Option<BaseRelease> {
    let marker = format!("/{REPO}/releases/tag/v");
    let at = body.find(&marker)? + marker.len();
    let tag: String = body[at..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
        .collect();
    let version = BaseVersion::parse(&tag)?;
    let name = file_name(target, &version);
    Some(BaseRelease {
        url: download_url(&version, &name),
        sums_url: download_url(&version, SUMS),
        version,
        name,
        size: 0,
        digest: None,
    })
}

/// The SHA-256 `sums` gives the file `name`, its lines as `sha256sum` writes them.
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hex = words.next()?;
        let file = words.next()?.trim_start_matches('*');
        (file == name).then(|| parse_sha(hex)).flatten()
    })
}

/// The latest BaseOS release for `target`, through `http`: from GitHub's API, else from the
/// release's own page.
pub fn check(http: &mut dyn Http, target: &str) -> Result<BaseRelease, Fail> {
    if let Some((200, body)) = http.get(&latest_url()) {
        if let Some(release) = parse_release(&String::from_utf8_lossy(&body), target) {
            return Ok(release);
        }
    }
    match http.get(&latest_page_url()) {
        Some((200, body)) => {
            parse_release_page(&String::from_utf8_lossy(&body), target).ok_or(Fail::Unreachable)
        }
        _ => Err(Fail::Unreachable),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseNews {
    Checked(BaseRelease),
    /// So many bytes of so many have come down.
    Progress(u64, u64),
    Verifying,
    /// The `.bosupd` is on the card, whole: BaseOS installs it at the next boot.
    Ready(BaseVersion),
    Failed(Fail),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseJob {
    Check(String),
    Fetch(BaseRelease),
    Stop,
}

pub trait BaseJobs: Send {
    fn ask(&mut self, job: BaseJob);
    fn news(&mut self) -> Vec<BaseNews>;
}

/// Fetches `release`'s `.bosupd` to `root`, the card's top, and checks it, telling how it
/// goes: `root/<name>` once it is whole and right, nothing at all otherwise.
pub fn fetch(
    root: &Path,
    release: &BaseRelease,
    http: &mut dyn Http,
    tools: &mut dyn Tools,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(BaseNews),
) -> Result<(), Fail> {
    // the release's SHA256SUMS, else the SHA-256 GitHub's API gave: none, no fetch
    let listed = match http.get(&release.sums_url) {
        Some((200, body)) => sum_for(&String::from_utf8_lossy(&body), &release.name),
        _ => None,
    };
    let want = listed
        .or_else(|| release.digest.clone())
        .ok_or(Fail::Unreachable)?;

    let part = root.join(PART);
    let _ = std::fs::remove_file(&part);
    let mut child = tools
        .download(&release.url, &part)
        .map_err(|_| Fail::Download)?;
    let total = release.size;
    let fetched = loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&part);
            return Err(Fail::Stopped);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {}
            Err(_) => break false,
        }
        let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        tell(BaseNews::Progress(got, total));
        std::thread::sleep(Duration::from_millis(PROGRESS_MS));
    };
    if !fetched {
        let _ = std::fs::remove_file(&part);
        return Err(Fail::Download);
    }
    let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    tell(BaseNews::Progress(got, total.max(got)));

    tell(BaseNews::Verifying);
    if sha256_file(&part).ok().as_deref() != Some(want.as_str()) {
        let _ = std::fs::remove_file(&part);
        return Err(Fail::Corrupt);
    }
    let file = root.join(&release.name);
    if std::fs::rename(&part, &file).is_err() {
        let _ = std::fs::remove_file(&part);
        return Err(Fail::Download);
    }
    // on the card before the restart
    if let Ok(f) = std::fs::File::open(&file) {
        let _ = f.sync_all();
    }
    Ok(())
}

/// Checks and fetches on a thread of its own, one job at a time.
pub struct BaseWorker {
    jobs: Sender<BaseJob>,
    news: Receiver<BaseNews>,
    stop: Arc<AtomicBool>,
}

impl BaseWorker {
    pub fn spawn(root: PathBuf) -> BaseWorker {
        let (jobs, rx) = channel::<BaseJob>();
        let (tx, news) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let _ = std::thread::Builder::new()
            .name("omega-baseos-update".into())
            .spawn(move || {
                for job in rx {
                    stopping.store(false, Ordering::Relaxed);
                    let said = match job {
                        BaseJob::Check(target) => match check(&mut Curl, &target) {
                            Ok(release) => BaseNews::Checked(release),
                            Err(fail) => BaseNews::Failed(fail),
                        },
                        BaseJob::Fetch(release) => {
                            let mut tools = CardTools { root: root.clone() };
                            let mut tell = |n| {
                                let _ = tx.send(n);
                            };
                            match fetch(
                                &root, &release, &mut Curl, &mut tools, &stopping, &mut tell,
                            ) {
                                Ok(()) => BaseNews::Ready(release.version),
                                Err(fail) => BaseNews::Failed(fail),
                            }
                        }
                        BaseJob::Stop => continue,
                    };
                    let _ = tx.send(said);
                }
            });
        BaseWorker { jobs, news, stop }
    }
}

impl BaseJobs for BaseWorker {
    fn ask(&mut self, job: BaseJob) {
        match job {
            BaseJob::Stop => self.stop.store(true, Ordering::Relaxed),
            job => {
                let _ = self.jobs.send(job);
            }
        }
    }

    fn news(&mut self) -> Vec<BaseNews> {
        self.news.try_iter().collect()
    }
}

/// No BaseOS updates: a build off the handheld, or the tests, unless they hand their own.
#[derive(Default)]
pub struct NoBaseJobs;

impl BaseJobs for NoBaseJobs {
    fn ask(&mut self, _job: BaseJob) {}

    fn news(&mut self) -> Vec<BaseNews> {
        Vec::new()
    }
}

/// Where a BaseOS update stands, as the UPDATE screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseState {
    /// Not asked yet this boot.
    Unknown,
    Checking,
    /// The latest release is the one running, or older.
    UpToDate,
    Available(BaseRelease),
    Downloading {
        got: u64,
        total: u64,
        release: BaseRelease,
    },
    Verifying(BaseRelease),
    /// On the card and whole: the handheld restarts for BaseOS to install it.
    Ready(BaseVersion),
    Failed {
        fail: Fail,
        release: Option<BaseRelease>,
    },
}

pub struct BaseUpdates {
    jobs: Box<dyn BaseJobs>,
    state: BaseState,
    /// The BaseOS running; None off BaseOS, where there is nothing to update.
    installed: Option<Installed>,
}

impl BaseUpdates {
    pub fn new(jobs: Box<dyn BaseJobs>, installed: Option<Installed>) -> Self {
        BaseUpdates {
            jobs,
            state: BaseState::Unknown,
            installed,
        }
    }

    /// None: not on BaseOS, or one that does not say what it is.
    pub fn none() -> Self {
        BaseUpdates::new(Box::new(NoBaseJobs), None)
    }

    pub fn state(&self) -> &BaseState {
        &self.state
    }

    pub fn installed(&self) -> Option<&Installed> {
        self.installed.as_ref()
    }

    pub fn available(&self) -> Option<&BaseRelease> {
        match &self.state {
            BaseState::Available(r) => Some(r),
            _ => None,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.state,
            BaseState::Checking | BaseState::Downloading { .. } | BaseState::Verifying(_)
        )
    }

    pub fn installing(&self) -> bool {
        matches!(
            self.state,
            BaseState::Downloading { .. } | BaseState::Verifying(_)
        )
    }

    pub fn ready(&self) -> bool {
        matches!(self.state, BaseState::Ready(_))
    }

    pub fn check(&mut self) {
        let Some(installed) = &self.installed else {
            return;
        };
        if self.busy() || self.ready() {
            return;
        }
        self.state = BaseState::Checking;
        self.jobs.ask(BaseJob::Check(installed.target.clone()));
    }

    /// Fetches the release found, or the one whose fetch failed.
    pub fn install(&mut self) {
        let release = match &self.state {
            BaseState::Available(r) => r.clone(),
            BaseState::Failed {
                release: Some(r), ..
            } => r.clone(),
            _ => return,
        };
        self.state = BaseState::Downloading {
            got: 0,
            total: release.size,
            release: release.clone(),
        };
        self.jobs.ask(BaseJob::Fetch(release));
    }

    pub fn stop(&mut self) {
        if self.installing() {
            self.jobs.ask(BaseJob::Stop);
        }
    }

    fn release(&self) -> Option<BaseRelease> {
        match &self.state {
            BaseState::Available(r)
            | BaseState::Verifying(r)
            | BaseState::Downloading { release: r, .. } => Some(r.clone()),
            BaseState::Failed { release, .. } => release.clone(),
            _ => None,
        }
    }

    pub fn tick(&mut self) {
        for news in self.jobs.news() {
            self.state = match news {
                BaseNews::Checked(release) => match &self.installed {
                    Some(i) if release.version.newer_than(&i.version) => {
                        BaseState::Available(release)
                    }
                    _ => BaseState::UpToDate,
                },
                BaseNews::Progress(got, total) => match self.release() {
                    Some(release) => BaseState::Downloading {
                        got,
                        total,
                        release,
                    },
                    None => continue,
                },
                BaseNews::Verifying => match self.release() {
                    Some(r) => BaseState::Verifying(r),
                    None => continue,
                },
                BaseNews::Ready(version) => BaseState::Ready(version),
                BaseNews::Failed(Fail::Stopped) => match self.release() {
                    Some(r) => BaseState::Available(r),
                    None => BaseState::Unknown,
                },
                BaseNews::Failed(fail) => BaseState::Failed {
                    fail,
                    release: self.release(),
                },
            };
        }
    }
}

/// BaseOS's updates for the handheld: a worker on a card running BaseOS, none elsewhere.
pub fn base_updates(root: &Path) -> BaseUpdates {
    match Installed::current() {
        Some(installed) if cfg!(feature = "device") => BaseUpdates::new(
            Box::new(BaseWorker::spawn(root.to_path_buf())),
            Some(installed),
        ),
        _ => BaseUpdates::none(),
    }
}
