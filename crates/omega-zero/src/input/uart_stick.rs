//! The Miyoo A30's stick, which is no input device: a small chip beside it sends where it is
//! pushed down a serial line, over and over, as six-byte frames (0xFF, two bytes of nothing,
//! across, down, 0xFE), each axis 0 to 255. Read here into the same `Sticks` and `Hat` the
//! pads' sticks go through, so the stick works the d-pad and a game's stick like any other.
//!
//! The stock firmware calibrates it into /config/joypad.config (`x_min=`, `x_max=`, `x_zero=`,
//! and the same for y); where there is none, its reach is learnt as it is pushed, from a guess.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use omega_input::RawEvent;

use super::evdev::{Ev, Hat, ABS_X, ABS_Y, EV_ABS};
use super::sticks::Sticks;

/// Where the A30's firmware has the stick's line: ttyS2 on the firmware spruceOS knows, ttyS0
/// on the one MinUI was made on. The one that sends frames is kept.
const PORTS: [&str; 2] = ["/dev/ttyS2", "/dev/ttyS0"];
pub const CALIBRATION: &str = "/config/joypad.config";

const MAGIC: u8 = 0xFF;
const MAGIC_END: u8 = 0xFE;
const FRAME: usize = 6;

/// What a pushed stick reads as, either side of its middle: the reach `Sticks` and `Hat` get.
pub const REACH: (i32, i32) = (-127, 127);

/// How long a port is listened to for a frame before the next is tried.
const PROBE: Duration = Duration::from_millis(400);
/// A rest after each read, so several frames come in at once (the newest wins): a fraction of
/// the wakeups, for a position at most this much older.
const BATCH: Duration = Duration::from_millis(10);

/// The newest whole frame in `bytes`: across and down.
pub fn last_frame(bytes: &[u8]) -> Option<(u8, u8)> {
    bytes
        .windows(FRAME)
        .rev()
        .find(|w| w[0] == MAGIC && w[FRAME - 1] == MAGIC_END)
        .map(|w| (w[3], w[4]))
}

/// One axis's reach as read off the line: its two ends and its middle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    pub min: i32,
    pub zero: i32,
    pub max: i32,
}

impl Axis {
    /// A guess at an axis no one has calibrated, widened as it is pushed further (MinUI's).
    pub const GUESS: Axis = Axis {
        min: 64,
        zero: 128,
        max: 192,
    };

    /// `raw` from -127 to 127 either side of the middle, the reach widened if `raw` is past it
    /// (with a margin, as the ends read a little further each push).
    pub fn read(&mut self, raw: u8) -> i32 {
        let raw = i32::from(raw);
        if raw > self.max {
            self.max = raw;
        }
        if raw < self.min {
            self.min = raw;
        }
        let (span, off) = if raw >= self.zero {
            (self.max - self.zero, raw - self.zero)
        } else {
            (self.zero - self.min, raw - self.zero)
        };
        if span <= 0 {
            return 0;
        }
        (off * 127 / span).clamp(-127, 127)
    }
}

/// The stock firmware's calibration, from its `name=value` lines; None unless it has both axes
/// whole and in order.
pub fn parse_calibration(text: &str) -> Option<[Axis; 2]> {
    let get = |name: &str| {
        text.lines().find_map(|line| {
            let (k, v) = line.split_once('=')?;
            (k.trim() == name).then(|| v.trim().parse::<i32>().ok())?
        })
    };
    let axis = |p: &str| {
        let a = Axis {
            min: get(&format!("{p}_min"))?,
            zero: get(&format!("{p}_zero"))?,
            max: get(&format!("{p}_max"))?,
        };
        (a.min < a.zero && a.zero < a.max).then_some(a)
    };
    Some([axis("x")?, axis("y")?])
}

/// Reads the A30's stick on a thread of its own into `queue`, if this is an A30 with one.
pub fn spawn(queue: std::sync::Arc<Mutex<Vec<RawEvent>>>) {
    let spawned = std::thread::Builder::new()
        .name("omega-input-stick".into())
        .spawn(move || {
            let Some((port, mut line)) = PORTS.iter().find_map(|p| probe(p).map(|l| (*p, l)))
            else {
                eprintln!(
                    "omega-zero: input stick: no frames on {}",
                    PORTS.join(" or ")
                );
                return;
            };
            let axes = std::fs::read_to_string(CALIBRATION)
                .ok()
                .and_then(|t| parse_calibration(&t));
            eprintln!("omega-zero: input stick on {port}, calibration {axes:?}");
            read(&mut line, axes.unwrap_or([Axis::GUESS; 2]), &queue);
        });
    if let Err(e) = spawned {
        eprintln!("omega-zero: input stick: {e}");
    }
}

/// `port` opened as the stick's line, if a frame comes down it soon.
fn probe(port: &str) -> Option<File> {
    if !Path::new(port).exists() {
        return None;
    }
    let mut line = match open_line(port) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("omega-zero: input stick {port}: {e}");
            return None;
        }
    };
    let began = Instant::now();
    let mut seen = Vec::new();
    let mut buf = [0u8; 64];
    while began.elapsed() < PROBE {
        match line.read(&mut buf) {
            Ok(0) => std::thread::sleep(BATCH),
            Ok(n) => {
                seen.extend_from_slice(&buf[..n]);
                if last_frame(&seen).is_some() {
                    return Some(line);
                }
            }
            Err(_) => return None,
        }
    }
    None
}

fn read(line: &mut File, mut axes: [Axis; 2], queue: &Mutex<Vec<RawEvent>>) {
    let sticks = Sticks::of(|code| matches!(code, ABS_X | ABS_Y).then_some(REACH));
    let mut hat = match sticks.left() {
        Some(left) => Hat::with_stick_on(left),
        None => return,
    };
    let mut was = (0, 0);
    let mut buf = [0u8; 256];
    loop {
        let n = match line.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                eprintln!("omega-zero: input stick: {e}");
                return;
            }
        };
        if let Some((x, y)) = last_frame(&buf[..n]) {
            let now = (axes[0].read(x), axes[1].read(y));
            let mut events = Vec::new();
            for (code, value, before) in [(ABS_X, now.0, was.0), (ABS_Y, now.1, was.1)] {
                if value != before {
                    let ev = Ev {
                        kind: EV_ABS,
                        code,
                        value,
                    };
                    sticks.feed(ev);
                    events.extend(hat.feed(ev));
                }
            }
            was = now;
            if !events.is_empty() {
                crate::latency::read();
                queue
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .extend(events);
            }
        }
        std::thread::sleep(BATCH);
    }
}

#[repr(C)]
struct Termios {
    iflag: u32,
    oflag: u32,
    cflag: u32,
    lflag: u32,
    line: u8,
    cc: [u8; 32],
    ispeed: u32,
    ospeed: u32,
}

/// `port` opened raw at 9600 baud, eight bits, no parity, one stop bit, blocking until a byte.
fn open_line(port: &str) -> std::io::Result<File> {
    extern "C" {
        fn tcgetattr(fd: i32, t: *mut Termios) -> i32;
        fn tcsetattr(fd: i32, when: i32, t: *const Termios) -> i32;
        fn cfmakeraw(t: *mut Termios);
        fn cfsetspeed(t: *mut Termios, speed: u32) -> i32;
        fn tcflush(fd: i32, queue: i32) -> i32;
    }
    const B9600: u32 = 0o15;
    const CLOCAL: u32 = 0o4000;
    const CREAD: u32 = 0o200;
    const CSTOPB: u32 = 0o100;
    const CRTSCTS: u32 = 0o20000000000;
    const VTIME: usize = 5;
    const VMIN: usize = 6;
    const TCSANOW: i32 = 0;
    const TCIFLUSH: i32 = 0;

    // without the line becoming this process's terminal
    const O_NOCTTY: i32 = 0o400;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_NOCTTY)
        .open(port)?;
    let fd = file.as_raw_fd();
    let mut t: Termios = unsafe { std::mem::zeroed() };
    if unsafe { tcgetattr(fd, &mut t) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    unsafe {
        cfmakeraw(&mut t);
        cfsetspeed(&mut t, B9600);
    }
    t.cflag |= CLOCAL | CREAD;
    t.cflag &= !(CSTOPB | CRTSCTS);
    t.cc[VMIN] = 1;
    t.cc[VTIME] = 1;
    unsafe { tcflush(fd, TCIFLUSH) };
    if unsafe { tcsetattr(fd, TCSANOW, &t) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_whole_frame_is_read_and_a_torn_one_skipped() {
        let bytes = [
            0x12, 0xFF, 0, 0, 10, 20, 0xFE, 0xFF, 0, 0, 30, 40, 0xFE, 0xFF, 0, 0, 50,
        ];
        assert_eq!(last_frame(&bytes), Some((30, 40)));
        assert_eq!(last_frame(&[0xFF, 0, 0, 1]), None);
    }

    #[test]
    fn an_axis_reads_from_its_middle_to_either_end() {
        let mut a = Axis {
            min: 40,
            zero: 120,
            max: 220,
        };
        assert_eq!(a.read(120), 0);
        assert_eq!(a.read(220), 127);
        assert_eq!(a.read(40), -127);
        assert_eq!(a.read(170), 63);
    }

    #[test]
    fn a_guessed_axis_widens_as_it_is_pushed_further() {
        let mut a = Axis::GUESS;
        assert_eq!(a.read(250), 127);
        assert_eq!(a.max, 250);
        assert_eq!(a.read(189), 63);
    }

    #[test]
    fn the_stock_calibration_is_read_and_a_broken_one_refused() {
        let text = "x_min=38\nx_max=214\nx_zero=127\ny_min=41\ny_max=219\ny_zero=131\n";
        let [x, y] = parse_calibration(text).unwrap();
        assert_eq!((x.min, x.zero, x.max), (38, 127, 214));
        assert_eq!((y.min, y.zero, y.max), (41, 131, 219));
        assert_eq!(parse_calibration("x_min=38\nx_max=214\n"), None);
        assert_eq!(
            parse_calibration("x_min=200\nx_max=100\nx_zero=150\ny_min=1\ny_max=3\ny_zero=2"),
            None
        );
    }
}
