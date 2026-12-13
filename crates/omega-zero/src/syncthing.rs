//! Syncthing: keeps the card's saves, and the resume state of each game, in step with a
//! computer and the other handhelds on the same network, without anyone noticing it.
//!
//! It runs only while it can do no harm. [`want`] says what it should be doing from three facts,
//! and [`Syncthing::tick`] brings the process to it: running in a menu with Wi-Fi, frozen
//! (SIGSTOP, no CPU and no card) with a game open or no network, and gone when switched off or
//! when the handheld goes down, killed at once: it writes to a temporary file and renames it,
//! and its database survives a cut, so there is no tidy shutdown to wait for.
//!
//! Whatever touches the system goes through [`SyncDaemon`]: on the handheld it is the syncthing
//! binary on the card, on the desktop and in the tests a stand-in that starts nothing.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use omega_input::Millis;

/// The folder of the card the program, its settings and its database live in, under System/ and
/// Config/.
pub const PROGRAM: &str = "System/syncthing/syncthing";
pub const HOME: &str = "Config/syncthing";

/// What omega-zero keeps in Config/syncthing: the web login and the API key.
pub const CONF: &str = "emellie.conf";
/// Written once the folders are set up through the API: what the user changes in the web
/// interface after that is not set again.
pub const CONFIGURED: &str = "emellie.configured";

pub const GUI_PORT: u16 = 8384;
pub const GUI_USER: &str = "emellie";

/// Syncthing does not start before this long after the frontend does, so as not to compete with
/// the menu loading.
pub const START_DELAY_MS: Millis = 15_000;

/// How long after one that died or failed to start another is tried.
pub const RETRY_MS: Millis = 30_000;

/// The folders every card shares, by these ids, so each handheld and the computer meet in the
/// same two without picking them by hand: the folder's id, its name, its place on the card and
/// how many old copies of a file it keeps.
pub const FOLDERS: [(&str, &str, &str, u8); 2] = [
    ("emellie-saves", "Emellie Saves", "Saves", 5),
    ("emellie-states", "Emellie Resume States", "States", 2),
];

/// States/'s .stignore: of all the states, only the one made as a game is put away.
pub const STATES_IGNORE: &str = "!resume.state\n*\n";

/// How many characters of its device ID Syncthing's web interface shows first.
pub const SHORT_ID: usize = 7;

/// What Syncthing should be doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// Not running.
    Off,
    /// Frozen where it is, if it is running.
    Paused,
    Running,
}

/// What Syncthing should be doing: nothing when it is switched off in Settings, frozen with no
/// network joined or outside the menus (a game open, the handheld dozing), running otherwise.
pub fn want(enabled: bool, online: bool, in_menu: bool) -> Want {
    if !enabled {
        Want::Off
    } else if online && in_menu {
        Want::Running
    } else {
        Want::Paused
    }
}

/// The syncthing process on the running system.
pub trait SyncDaemon: Send {
    /// Tells it where the card is, and ends a Syncthing an earlier run of omega-zero left.
    fn attach(&mut self, root: &Path);

    /// The card has the program to run.
    fn present(&self) -> bool;

    /// Starts it, unless it is running. It returns at once: setting up a card for the first
    /// time takes a while, and goes on without the caller.
    fn start(&mut self);

    /// Freezes it, at once.
    fn pause(&mut self);

    /// Lets it go on, at once.
    fn resume(&mut self);

    /// Kills it, at once and without waiting for it.
    fn stop(&mut self);

    /// It was started and has not ended since.
    fn alive(&self) -> bool;

    /// The password of its web interface, once there is one.
    fn password(&self) -> Option<String>;

    /// Its device ID, once it has told.
    fn id(&self) -> Option<String>;
}

/// Syncthing as the app keeps it: the process, and what it was last told to do.
pub struct Syncthing {
    daemon: Box<dyn SyncDaemon>,
    now: Want,
    /// Not before this time is a Syncthing that ended started again.
    retry_at: Millis,
}

impl Syncthing {
    pub fn new(daemon: Box<dyn SyncDaemon>) -> Self {
        Syncthing {
            daemon,
            now: Want::Off,
            retry_at: 0,
        }
    }

    /// As omega-zero starts: the card is at `root`.
    pub fn attach(&mut self, root: &Path) {
        self.daemon.attach(root);
    }

    pub fn present(&self) -> bool {
        self.daemon.present()
    }

    pub fn password(&self) -> Option<String> {
        self.daemon.password()
    }

    pub fn id(&self) -> Option<String> {
        self.daemon.id()
    }

    /// What it was last told to do.
    pub fn doing(&self) -> Want {
        self.now
    }

    /// Brings the process to `want`, with `now` the time since the frontend started.
    pub fn tick(&mut self, now: Millis, want: Want) {
        if self.now != Want::Off && !self.daemon.alive() {
            // it ended or never started: left alone a while, then tried again
            self.now = Want::Off;
            self.retry_at = now + RETRY_MS;
        }
        match (want, self.now) {
            (Want::Off, Want::Off) => {}
            (Want::Off, _) => self.stop(),
            (Want::Paused, Want::Running) => {
                self.daemon.pause();
                self.now = Want::Paused;
            }
            (Want::Paused, _) => {}
            (Want::Running, Want::Paused) => {
                self.daemon.resume();
                self.now = Want::Running;
            }
            (Want::Running, Want::Running) => {}
            (Want::Running, Want::Off) => {
                if now >= START_DELAY_MS && now >= self.retry_at && self.daemon.present() {
                    self.daemon.start();
                    self.now = Want::Running;
                }
            }
        }
    }

    /// Kills it now, for the handheld is going down or leaving for another program.
    pub fn stop(&mut self) {
        self.daemon.stop();
        self.now = Want::Off;
    }
}

pub fn sync_daemon() -> Box<dyn SyncDaemon> {
    #[cfg(feature = "device")]
    {
        Box::new(device::Daemon::spawn())
    }
    #[cfg(not(feature = "device"))]
    {
        Box::new(SimSync)
    }
}

/// Syncthing for the desktop and the tests: nothing started, and no program on the card, so
/// Settings shows no row for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct SimSync;

impl SyncDaemon for SimSync {
    fn attach(&mut self, _root: &Path) {}

    fn present(&self) -> bool {
        false
    }

    fn start(&mut self) {}

    fn pause(&mut self) {}

    fn resume(&mut self) {}

    fn stop(&mut self) {}

    fn alive(&self) -> bool {
        false
    }

    fn password(&self) -> Option<String> {
        None
    }

    fn id(&self) -> Option<String> {
        None
    }
}

/// What Config/syncthing/emellie.conf holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conf {
    /// The web interface's password, shown in Settings.
    pub password: String,
    /// The key omega-zero's own requests carry.
    pub api_key: String,
}

impl Conf {
    pub fn parse(text: &str) -> Option<Conf> {
        let (mut password, mut api_key) = (None, None);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "password" => password = Some(value.to_string()),
                "api_key" => api_key = Some(value.to_string()),
                _ => {}
            }
        }
        Some(Conf {
            password: password.filter(|p| !p.is_empty())?,
            api_key: api_key.filter(|k| !k.is_empty())?,
        })
    }

    pub fn render(&self) -> String {
        format!(
            "# Syncthing's web interface at http://<this handheld's IP>:{GUI_PORT}, user {GUI_USER}.\npassword={}\napi_key={}\n",
            self.password, self.api_key
        )
    }
}

/// A new API key: 32 letters and digits, drawn from `random` without favouring any.
pub fn new_api_key(random: &mut impl Read) -> io::Result<String> {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    // 248 is the last whole multiple of 62 a byte reaches
    let mut key = String::with_capacity(32);
    let mut byte = [0u8; 1];
    for _ in 0..4096 {
        random.read_exact(&mut byte)?;
        if byte[0] < 248 {
            key.push(SET[usize::from(byte[0]) % SET.len()] as char);
            if key.len() == 32 {
                return Ok(key);
            }
        }
    }
    Err(io::Error::other(
        "the random source gives too few usable bytes",
    ))
}

/// The first characters of a device ID, as Syncthing's web interface shows it.
pub fn short_id(id: &str) -> String {
    id.chars().take(SHORT_ID).collect()
}

/// `text` as a JSON string, quotes and all.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The options set once: nothing leaves the local network, and nothing is reported or upgraded.
pub fn options_json() -> &'static str {
    "{\"globalAnnounceEnabled\":false,\"relaysEnabled\":false,\"natEnabled\":false,\
\"urAccepted\":-1,\"crashReportingEnabled\":false,\"autoUpgradeIntervalH\":0}"
}

/// The folder `id`, called `label`, at `path`: both ways, with no permissions (the card is FAT),
/// watched for changes, and keeping `keep` old copies of what a change replaces.
pub fn folder_json(id: &str, label: &str, path: &str, keep: u8) -> String {
    format!(
        "{{\"id\":{},\"label\":{},\"path\":{},\"type\":\"sendreceive\",\"ignorePerms\":true,\
\"fsWatcherEnabled\":true,\"versioning\":{{\"type\":\"simple\",\"params\":{{\"keep\":\"{keep}\"}}}}}}",
        json_string(id),
        json_string(label),
        json_string(path)
    )
}

/// A request to the web interface on this handheld, as HTTP/1.0 so the reply ends where the
/// connection does.
pub fn http_request(method: &str, path: &str, api_key: &str, body: &str) -> Vec<u8> {
    format!(
        "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{GUI_PORT}\r\nX-API-Key: {api_key}\r\n\
Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// The status and the body of a reply.
pub fn http_reply(reply: &[u8]) -> Option<(u16, String)> {
    let text = String::from_utf8_lossy(reply);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    Some((status, body.to_string()))
}

/// The device ID in the reply of `GET /rest/system/status`.
pub fn my_id(body: &str) -> Option<String> {
    let json = crate::json::Json::parse(body)?;
    Some(json.get("myID")?.text()?.to_string())
}

/// Where the program, its settings and the folders it keeps are, for a card at `root`.
pub fn program(root: &Path) -> PathBuf {
    root.join(PROGRAM)
}

pub fn home(root: &Path) -> PathBuf {
    root.join(HOME)
}

#[cfg(feature = "device")]
mod device {
    use std::ffi::{c_int, c_long};
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::Duration;

    use omega_store::atomic_write;

    use super::*;

    /// Where the process group is written, so an omega-zero that starts after one that fell
    /// ends the Syncthing it left.
    const PIDFILE: &str = "/tmp/emellie-syncthing.pid";

    const SIGKILL: c_int = 9;
    const SIGCONT: c_int = 18;
    const SIGSTOP: c_int = 19;
    const PRIO_PROCESS: c_int = 0;
    const NICEST: c_int = 19;
    /// ioprio_set's who for the calling process, and its class "idle", the card's last.
    const IOPRIO_WHO_PROCESS: c_long = 1;
    const IOPRIO_IDLE: c_long = 3 << 13;

    #[cfg(target_arch = "aarch64")]
    const SYS_IOPRIO_SET: c_long = 30;
    #[cfg(target_arch = "arm")]
    const SYS_IOPRIO_SET: c_long = 314;
    #[cfg(target_arch = "x86_64")]
    const SYS_IOPRIO_SET: c_long = 251;

    extern "C" {
        fn kill(pid: i32, sig: c_int) -> c_int;
        fn setpriority(which: c_int, who: u32, prio: c_int) -> c_int;
        fn syscall(number: c_long, ...) -> c_long;
    }

    #[derive(Default)]
    struct Shared {
        /// It is meant to be running.
        run: bool,
        paused: bool,
        /// The process group: syncthing serve is a monitor and a child.
        group: Option<i32>,
        id: Option<String>,
        /// Changes with every start and stop, so that a worker still at the one before knows.
        epoch: u64,
    }

    #[derive(Clone)]
    struct Paths {
        root: PathBuf,
    }

    impl Paths {
        fn home(&self) -> PathBuf {
            home(&self.root)
        }
    }

    pub struct Daemon {
        paths: Option<Paths>,
        shared: Arc<Mutex<Shared>>,
        jobs: Sender<(Paths, u64)>,
    }

    fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
        shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn signal_group(group: i32, sig: c_int) {
        // SAFETY: kill takes plain integers and touches no memory of ours; a negative pid is
        // the process group, which is the daemon's own (setsid)
        unsafe {
            kill(-group, sig);
        }
    }

    impl Daemon {
        pub fn spawn() -> Self {
            let shared = Arc::new(Mutex::new(Shared::default()));
            let (jobs, rx) = channel::<(Paths, u64)>();
            let worker = Arc::clone(&shared);
            std::thread::spawn(move || {
                for (paths, epoch) in rx {
                    run(&worker, &paths, epoch);
                }
            });
            Daemon {
                paths: None,
                shared,
                jobs,
            }
        }
    }

    impl SyncDaemon for Daemon {
        fn attach(&mut self, root: &Path) {
            kill_stale();
            self.paths = Some(Paths {
                root: root.to_path_buf(),
            });
        }

        fn present(&self) -> bool {
            self.paths
                .as_ref()
                .is_some_and(|p| program(&p.root).is_file())
        }

        fn start(&mut self) {
            let Some(paths) = self.paths.clone().filter(|_| self.present()) else {
                return;
            };
            let mut s = lock(&self.shared);
            if s.run {
                return;
            }
            s.run = true;
            s.paused = false;
            s.id = None;
            s.epoch += 1;
            let _ = self.jobs.send((paths, s.epoch));
        }

        fn pause(&mut self) {
            let mut s = lock(&self.shared);
            s.paused = true;
            if let Some(group) = s.group {
                signal_group(group, SIGSTOP);
            }
        }

        fn resume(&mut self) {
            let mut s = lock(&self.shared);
            s.paused = false;
            if let Some(group) = s.group {
                signal_group(group, SIGCONT);
            }
        }

        fn stop(&mut self) {
            let mut s = lock(&self.shared);
            s.run = false;
            s.paused = false;
            s.id = None;
            s.epoch += 1;
            if let Some(group) = s.group.take() {
                signal_group(group, SIGKILL);
            }
            let _ = std::fs::remove_file(PIDFILE);
        }

        fn alive(&self) -> bool {
            lock(&self.shared).run
        }

        fn password(&self) -> Option<String> {
            let text = std::fs::read_to_string(self.paths.as_ref()?.home().join(CONF)).ok()?;
            Some(Conf::parse(&text)?.password)
        }

        fn id(&self) -> Option<String> {
            lock(&self.shared).id.clone()
        }
    }

    /// Ends the Syncthing an omega-zero that fell left behind.
    fn kill_stale() {
        let Some(pid) = std::fs::read_to_string(PIDFILE)
            .ok()
            .and_then(|t| t.trim().parse::<i32>().ok())
            .filter(|&p| p > 1)
        else {
            return;
        };
        let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if String::from_utf8_lossy(&cmdline).contains("syncthing") {
            eprintln!("omega-zero: syncthing: ending one left behind ({pid})");
            signal_group(pid, SIGKILL);
            // SAFETY: as in signal_group
            unsafe {
                kill(pid, SIGKILL);
            }
        }
        let _ = std::fs::remove_file(PIDFILE);
    }

    fn still(shared: &Mutex<Shared>, epoch: u64) -> bool {
        let s = lock(shared);
        s.run && s.epoch == epoch
    }

    /// Says it ended, if this worker's start is still the one wanted.
    fn ended(shared: &Mutex<Shared>, epoch: u64) {
        let mut s = lock(shared);
        if s.epoch == epoch {
            s.run = false;
            s.group = None;
            let _ = std::fs::remove_file(PIDFILE);
        }
    }

    /// One start, on the worker's thread: sets a new card up, starts Syncthing, configures it
    /// the first time and then watches over it.
    fn run(shared: &Mutex<Shared>, paths: &Paths, epoch: u64) {
        let conf = match prepare(paths) {
            Ok(conf) => conf,
            Err(e) => {
                eprintln!("omega-zero: syncthing: {e}");
                return ended(shared, epoch);
            }
        };
        if !still(shared, epoch) {
            return;
        }
        let mut child = match serve(paths, &conf) {
            Ok(child) => child,
            Err(e) => {
                eprintln!(
                    "omega-zero: syncthing: {}: {e}",
                    program(&paths.root).display()
                );
                return ended(shared, epoch);
            }
        };
        let group = child.id() as i32;
        {
            let mut s = lock(shared);
            if !(s.run && s.epoch == epoch) {
                drop(s);
                signal_group(group, SIGKILL);
                let _ = child.wait();
                return;
            }
            s.group = Some(group);
            if s.paused {
                signal_group(group, SIGSTOP);
            }
            let _ = std::fs::write(PIDFILE, group.to_string());
        }
        let mut waited = 0;
        let mut configured = paths.home().join(CONFIGURED).exists();
        let mut known = false;
        while still(shared, epoch) {
            match child.try_wait() {
                Ok(None) => {}
                _ => {
                    eprintln!("omega-zero: syncthing: it ended");
                    return ended(shared, epoch);
                }
            }
            let frozen = lock(shared).paused;
            let settled = known && configured;
            if !frozen && !settled && waited < 120 {
                waited += 1;
                if let Ok((200, body)) = call("GET", "/rest/system/status", &conf.api_key, "") {
                    let id = my_id(&body);
                    if still(shared, epoch) {
                        lock(shared).id = id;
                    }
                    known = true;
                    if !configured {
                        match configure(paths, &conf.api_key) {
                            Ok(()) => configured = true,
                            Err(e) => {
                                eprintln!("omega-zero: syncthing: setting it up: {e}");
                                waited = 120;
                            }
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        // stopped from outside: stop() has signalled the group already; this only reaps it
        let _ = child.wait();
    }

    /// The card made ready for Syncthing: its folder, its login, its keys and the ignore file
    /// of States/.
    fn prepare(paths: &Paths) -> io::Result<Conf> {
        ensure_loopback();
        let home = paths.home();
        std::fs::create_dir_all(&home)?;
        let conf_path = home.join(CONF);
        let conf = match std::fs::read_to_string(&conf_path)
            .ok()
            .and_then(|t| Conf::parse(&t))
        {
            Some(conf) => conf,
            None => {
                let mut random = std::fs::File::open("/dev/urandom")?;
                let conf = Conf {
                    password: crate::ssh::new_password(&mut random)?,
                    api_key: new_api_key(&mut random)?,
                };
                atomic_write(&conf_path, conf.render().as_bytes())?;
                conf
            }
        };
        if !home.join("config.xml").exists() {
            generate(paths, &conf)?;
        }
        if !home.join(CONFIGURED).exists() {
            let states = paths.root.join("States");
            std::fs::create_dir_all(&states)?;
            std::fs::write(states.join(".stignore"), STATES_IGNORE)?;
        }
        Ok(conf)
    }

    /// Brings the loopback interface up if it is not: the Miyoo A30's system leaves it down,
    /// and Syncthing cannot listen on, or be asked at, 127.0.0.1 without it.
    fn ensure_loopback() {
        if std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).is_ok() {
            return;
        }
        eprintln!("omega-zero: syncthing: 127.0.0.1 is not there, bringing lo up");
        for (program, args) in [
            (
                "ifconfig",
                &["lo", "127.0.0.1", "netmask", "255.0.0.0", "up"][..],
            ),
            ("ip", &["addr", "add", "127.0.0.1/8", "dev", "lo"][..]),
            ("ip", &["link", "set", "lo", "up"][..]),
        ] {
            let _ = Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).is_ok() {
                return;
            }
        }
        eprintln!("omega-zero: syncthing: lo is still down");
    }

    /// syncthing generate: its keys and a config with the login, the password on its standard
    /// input so it never shows in a process list.
    fn generate(paths: &Paths, conf: &Conf) -> io::Result<()> {
        let mut child = Command::new(program(&paths.root))
            .args(["generate", "--home"])
            .arg(paths.home())
            .args([
                "--no-port-probing",
                "--gui-user",
                GUI_USER,
                "--gui-password",
                "-",
            ])
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut input) = child.stdin.take() {
            writeln!(input, "{}", conf.password)?;
        }
        let out = child.wait_with_output()?;
        if out.status.success() {
            return Ok(());
        }
        // what it said goes in the error, for the log: the last lines tell why
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<&str> = said.lines().collect();
        let tail = lines[lines.len().saturating_sub(6)..].join(" | ");
        Err(io::Error::other(format!(
            "generate: {}: {tail}",
            out.status
        )))
    }

    /// syncthing serve, as a daemon of its own, in the lowest priority there is.
    fn serve(paths: &Paths, conf: &Conf) -> io::Result<Child> {
        let home = paths.home();
        let mut command = Command::new(program(&paths.root));
        crate::spawn::as_a_daemon(&mut command)
            .args(["serve", "--home"])
            .arg(&home)
            .args([
                "--no-browser",
                "--no-port-probing",
                "--no-restart",
                "--no-upgrade",
                "--gui-address",
            ])
            .arg(format!("0.0.0.0:{GUI_PORT}"))
            .arg("--log-file")
            .arg(home.join("syncthing.log"))
            .args(["--log-max-size", "262144", "--log-max-old-files", "1"])
            .env("STGUIAPIKEY", &conf.api_key)
            .env("STNODEFAULTFOLDER", "1")
            .env("GOMAXPROCS", "1")
            .env("GOGC", "50")
            .env("GOMEMLIMIT", "96MiB")
            .current_dir("/")
            .stdin(Stdio::null());
        // what it prints before it has a log to print to (a crash, a refused start) is kept
        // beside it, for the next start to write over
        match std::fs::File::create(home.join("syncthing.out")) {
            Ok(out) => {
                if let Ok(err) = out.try_clone() {
                    command.stderr(err);
                }
                command.stdout(out);
            }
            Err(_) => {
                command.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        // SAFETY: between fork and exec the closure calls only setpriority and syscall, which
        // are async-signal-safe, and allocates nothing
        unsafe {
            command.pre_exec(|| {
                setpriority(PRIO_PROCESS, 0, NICEST);
                // the card's idle class is only honoured by some schedulers: no harm if not
                syscall(SYS_IOPRIO_SET, IOPRIO_WHO_PROCESS, 0 as c_long, IOPRIO_IDLE);
                Ok(())
            });
        }
        command.spawn()
    }

    /// One request to the web interface on this handheld: its status and its body.
    fn call(method: &str, path: &str, api_key: &str, body: &str) -> io::Result<(u16, String)> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, GUI_PORT));
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        stream.write_all(&http_request(method, path, api_key, body))?;
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply)?;
        http_reply(&reply).ok_or_else(|| io::Error::other("no reply"))
    }

    fn call_ok(method: &str, path: &str, api_key: &str, body: &str) -> io::Result<()> {
        match call(method, path, api_key, body)? {
            (200..=299, _) => Ok(()),
            // a folder that is not there is already gone
            (404, _) if method == "DELETE" => Ok(()),
            (status, text) => Err(io::Error::other(format!(
                "{method} {path}: {status} {}",
                text.chars().take(120).collect::<String>()
            ))),
        }
    }

    /// Sets Syncthing up through its REST API, the first time on a card: the local network
    /// only, the two folders, and none of Syncthing's own default one.
    fn configure(paths: &Paths, api_key: &str) -> io::Result<()> {
        call_ok("PATCH", "/rest/config/options", api_key, options_json())?;
        for (id, label, folder, keep) in FOLDERS {
            let path = paths.root.join(folder);
            let body = folder_json(id, label, &path.to_string_lossy(), keep);
            call_ok("PUT", &format!("/rest/config/folders/{id}"), api_key, &body)?;
        }
        call_ok("DELETE", "/rest/config/folders/default", api_key, "")?;
        std::fs::write(paths.home().join(CONFIGURED), "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn it_runs_only_in_a_menu_with_a_network() {
        assert_eq!(want(false, true, true), Want::Off);
        assert_eq!(want(false, false, false), Want::Off);
        assert_eq!(want(true, true, true), Want::Running);
        assert_eq!(want(true, false, true), Want::Paused);
        assert_eq!(want(true, true, false), Want::Paused);
        assert_eq!(want(true, false, false), Want::Paused);
    }

    #[derive(Default)]
    struct Log {
        asked: Vec<&'static str>,
        alive: bool,
        present: bool,
    }

    #[derive(Clone)]
    struct Fake(Arc<Mutex<Log>>);

    impl Fake {
        fn new() -> Fake {
            Fake(Arc::new(Mutex::new(Log {
                present: true,
                ..Log::default()
            })))
        }

        fn take(&self) -> Vec<&'static str> {
            std::mem::take(&mut self.0.lock().unwrap().asked)
        }

        fn ask(&self, what: &'static str) {
            self.0.lock().unwrap().asked.push(what);
        }
    }

    impl SyncDaemon for Fake {
        fn attach(&mut self, _root: &Path) {
            self.ask("attach");
        }

        fn present(&self) -> bool {
            self.0.lock().unwrap().present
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
            None
        }

        fn id(&self) -> Option<String> {
            None
        }
    }

    fn rig() -> (Syncthing, Fake) {
        let fake = Fake::new();
        (Syncthing::new(Box::new(fake.clone())), fake)
    }

    #[test]
    fn it_waits_for_the_menu_to_load_before_it_starts() {
        let (mut s, fake) = rig();
        s.tick(START_DELAY_MS - 1, Want::Running);
        assert!(fake.take().is_empty());
        s.tick(START_DELAY_MS, Want::Running);
        assert_eq!(fake.take(), ["start"]);
        s.tick(START_DELAY_MS + 16, Want::Running);
        assert!(fake.take().is_empty(), "started once");
    }

    #[test]
    fn it_freezes_with_a_game_open_and_goes_on_in_a_menu() {
        let (mut s, fake) = rig();
        s.tick(START_DELAY_MS, Want::Running);
        fake.take();
        s.tick(20_000, Want::Paused);
        s.tick(20_016, Want::Paused);
        assert_eq!(fake.take(), ["pause"]);
        assert_eq!(s.doing(), Want::Paused);
        s.tick(30_000, Want::Running);
        assert_eq!(fake.take(), ["resume"]);
        assert_eq!(s.doing(), Want::Running);
    }

    #[test]
    fn what_never_started_is_not_frozen_or_started_by_a_pause() {
        let (mut s, fake) = rig();
        s.tick(START_DELAY_MS, Want::Paused);
        s.tick(START_DELAY_MS + 16, Want::Off);
        assert!(fake.take().is_empty());
    }

    #[test]
    fn switching_it_off_kills_it_whether_it_runs_or_is_frozen() {
        for freeze in [false, true] {
            let (mut s, fake) = rig();
            s.tick(START_DELAY_MS, Want::Running);
            if freeze {
                s.tick(START_DELAY_MS + 1, Want::Paused);
            }
            fake.take();
            s.tick(START_DELAY_MS + 2, Want::Off);
            assert_eq!(fake.take(), ["stop"]);
            s.tick(START_DELAY_MS + 3, Want::Off);
            assert!(fake.take().is_empty());
        }
    }

    #[test]
    fn a_stop_for_shutting_down_leaves_it_off_until_asked_again() {
        let (mut s, fake) = rig();
        s.tick(START_DELAY_MS, Want::Running);
        fake.take();
        s.stop();
        assert_eq!(fake.take(), ["stop"]);
        assert_eq!(s.doing(), Want::Off);
    }

    #[test]
    fn it_starts_nothing_the_card_does_not_have() {
        let (mut s, fake) = rig();
        fake.0.lock().unwrap().present = false;
        s.tick(START_DELAY_MS, Want::Running);
        assert!(fake.take().is_empty());
        assert!(!s.present());
    }

    #[test]
    fn one_that_ended_is_started_again_after_a_while() {
        let (mut s, fake) = rig();
        s.tick(START_DELAY_MS, Want::Running);
        fake.take();
        fake.0.lock().unwrap().alive = false;
        let died = START_DELAY_MS + 100;
        s.tick(died, Want::Running);
        assert!(fake.take().is_empty());
        s.tick(died + RETRY_MS - 1, Want::Running);
        assert!(fake.take().is_empty());
        s.tick(died + RETRY_MS, Want::Running);
        assert_eq!(fake.take(), ["start"]);
    }

    #[test]
    fn the_conf_is_read_back_as_it_was_written() {
        let conf = Conf {
            password: "123456".into(),
            api_key: "abcDEF0123456789abcDEF0123456789".into(),
        };
        assert_eq!(Conf::parse(&conf.render()), Some(conf));
    }

    #[test]
    fn a_conf_missing_either_part_is_none() {
        assert_eq!(Conf::parse(""), None);
        assert_eq!(Conf::parse("password=123456\n"), None);
        assert_eq!(Conf::parse("api_key=k\npassword=\n"), None);
        assert_eq!(
            Conf::parse("# note\r\npassword = 654321 \r\nother=1\r\napi_key=k\r\n"),
            Some(Conf {
                password: "654321".into(),
                api_key: "k".into()
            })
        );
    }

    #[test]
    fn an_api_key_is_32_letters_and_digits() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        let key = new_api_key(&mut &bytes[..]).unwrap();
        assert_eq!(key.len(), 32);
        assert!(key.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(new_api_key(&mut &[][..]).is_err());
    }

    #[test]
    fn the_states_ignore_keeps_only_the_resume_state() {
        assert_eq!(STATES_IGNORE, "!resume.state\n*\n");
    }

    #[test]
    fn the_folders_json_has_what_syncthing_wants() {
        let json = folder_json("emellie-saves", "Emellie Saves", "/mnt/SDCARD/Saves", 5);
        let parsed = crate::json::Json::parse(&json).expect("valid JSON");
        let text = |key| parsed.get(key).and_then(|j| j.text()).map(str::to_string);
        assert_eq!(text("id").as_deref(), Some("emellie-saves"));
        assert_eq!(text("path").as_deref(), Some("/mnt/SDCARD/Saves"));
        assert_eq!(text("type").as_deref(), Some("sendreceive"));
        assert_eq!(
            parsed.get("ignorePerms"),
            Some(&crate::json::Json::Bool(true))
        );
        assert_eq!(
            parsed.get("fsWatcherEnabled"),
            Some(&crate::json::Json::Bool(true))
        );
        let versioning = parsed.get("versioning").unwrap();
        assert_eq!(
            versioning.get("type").and_then(|j| j.text()),
            Some("simple")
        );
        assert_eq!(
            versioning
                .get("params")
                .and_then(|p| p.get("keep"))
                .and_then(|j| j.text()),
            Some("5")
        );
    }

    #[test]
    fn a_path_with_a_quote_or_backslash_stays_valid_json() {
        let json = folder_json("id", "L", "/a\"b\\c", 2);
        let parsed = crate::json::Json::parse(&json).expect("valid JSON");
        assert_eq!(parsed.get("path").and_then(|j| j.text()), Some("/a\"b\\c"));
    }

    #[test]
    fn the_options_keep_everything_on_the_local_network() {
        let parsed = crate::json::Json::parse(options_json()).expect("valid JSON");
        for key in [
            "globalAnnounceEnabled",
            "relaysEnabled",
            "natEnabled",
            "crashReportingEnabled",
        ] {
            assert_eq!(
                parsed.get(key),
                Some(&crate::json::Json::Bool(false)),
                "{key}"
            );
        }
        assert_eq!(
            parsed.get("urAccepted"),
            Some(&crate::json::Json::Number(-1.0))
        );
        assert_eq!(
            parsed.get("autoUpgradeIntervalH"),
            Some(&crate::json::Json::Number(0.0))
        );
    }

    #[test]
    fn a_request_names_its_key_and_the_length_of_its_body() {
        let request =
            String::from_utf8(http_request("PUT", "/rest/x", "KEY", "{\"a\":1}")).unwrap();
        assert!(request.starts_with("PUT /rest/x HTTP/1.0\r\n"));
        assert!(request.contains("\r\nX-API-Key: KEY\r\n"));
        assert!(request.contains("\r\nContent-Length: 7\r\n"));
        assert!(request.ends_with("\r\n\r\n{\"a\":1}"));
    }

    #[test]
    fn a_reply_gives_its_status_and_body() {
        let reply = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"myID\":\"ABCDEFG-HIJKLMN\"}";
        let (status, body) = http_reply(reply).unwrap();
        assert_eq!(status, 200);
        assert_eq!(my_id(&body).as_deref(), Some("ABCDEFG-HIJKLMN"));
        assert_eq!(http_reply(b"garbage"), None);
        assert_eq!(my_id("{}"), None);
    }

    #[test]
    fn the_short_id_is_its_first_seven_characters() {
        assert_eq!(short_id("PWVOM4H-F4ZAACM"), "PWVOM4H");
        assert_eq!(short_id("AB"), "AB");
    }

    #[test]
    fn the_desktop_has_no_syncthing_to_show() {
        let mut sim = SimSync;
        sim.start();
        assert!(!sim.present() && !sim.alive());
    }
}
