use std::path::{Path, PathBuf};

use crate::atomic::atomic_write;
use crate::backdrop::{colour_index, BackdropStyle, BACKDROP_COLOURS};
use crate::font::Font;
use crate::platform::Platform;

/// The file in Config/ the frontend keeps its state in.
pub const STATE_FILE: &str = "emellie-slot.state";

pub const BRIGHTNESS_MAX: u8 = 9;
/// The sunlight a solar sensor cartridge (Boktai) sees, as mGBA and armGBA count it: 0 is dark,
/// 10 full sun.
pub const SUNLIGHT_MAX: u8 = 10;
pub const SUNLIGHT_DEFAULT: u8 = 5;
pub const VOLUME_MAX: u8 = 100;

pub const UTC_OFFSET_MIN: i16 = -720;
pub const UTC_OFFSET_MAX: i16 = 840;

pub const FF_SPEEDS: [u8; 4] = [2, 3, 4, 6];

pub const FF_SPEED_DEFAULT: u8 = 6;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AppState {
    pub cart: Option<String>,
    pub cart_platform: Option<Platform>,
    pub brightness: u8,
    /// The sunlight on a solar sensor cartridge, 0 to [`SUNLIGHT_MAX`].
    pub sunlight: u8,
    pub volume: u8,
    pub volume_hp: u8,
    pub muted: bool,
    pub muted_hp: bool,
    pub clock_set: bool,
    pub utc_offset_min: i16,
    pub ff_speed: u8,
    pub ff_sound: bool,
    pub colour_correction: bool,
    /// Each picture shown mixed half and half with the one before it, as a handheld's slow LCD
    /// blurred them: flicker drawn on alternate frames reads as see-through, as it was meant to.
    pub frame_blend: bool,
    /// The blue light filter: the whole screen warmed from 18:00 to 06:00 on the handheld's
    /// clock (Settings > Date & Time).
    pub blue_filter: bool,
    /// Home Wi-Fi is switched on.
    pub wifi: bool,
    /// SSH is switched on: BaseOS's dev images start its server at boot, and it is left
    /// running unless this is off.
    pub ssh: bool,
    /// Syncthing is switched on: it keeps the saves in step with other devices while the menus
    /// are showing and a network is joined.
    pub syncthing: bool,
    /// Bluetooth is switched on: omega-zero brings the radio up at boot, which BaseOS leaves
    /// blocked.
    pub bluetooth: bool,
    /// The shelf's background, once one was picked. Until then a card with a wallpaper shows
    /// it, and any other the default pattern.
    pub backdrop: Option<BackdropStyle>,
    /// The pattern drifts.
    pub backdrop_moving: bool,
    /// Which of [`BACKDROP_COLOURS`] the pattern is in.
    pub backdrop_colour: u8,
    /// The font the bar's actions write their big words in.
    pub font: Font,
    /// The system whose games were last in view, to come back to.
    pub system: Option<Platform>,
    /// The main menu's entry last opened, to come back lit.
    pub home_at: u8,
    /// The game last picked on each system's shelf, to come back to.
    pub picks: Vec<(Platform, String)>,
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            cart: None,
            cart_platform: None,
            brightness: 5,
            sunlight: SUNLIGHT_DEFAULT,
            volume: 60,
            volume_hp: 60,
            muted: false,
            muted_hp: false,
            clock_set: false,
            utc_offset_min: 0,
            ff_speed: FF_SPEED_DEFAULT,
            ff_sound: false,
            colour_correction: false,
            frame_blend: false,
            blue_filter: false,
            wifi: false,
            ssh: true,
            syncthing: false,
            bluetooth: false,
            backdrop: None,
            backdrop_moving: true,
            backdrop_colour: 0,
            font: Font::Bold,
            system: None,
            home_at: 3,
            picks: Vec::new(),
        }
    }
}

fn state_path(root: &Path) -> PathBuf {
    root.join("Config").join(STATE_FILE)
}

pub fn read_app_state(root: &Path) -> AppState {
    std::fs::read(state_path(root))
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|s| parse(&s))
        .unwrap_or_default()
}

pub fn write_app_state(root: &Path, s: &AppState) -> std::io::Result<()> {
    let text = format!(
        "cart={}\ncart_platform={}\nbrightness={}\nsunlight={}\nvolume={}\nvolume_hp={}\nmuted={}\nmuted_hp={}\nclock_set={}\nutc_offset_min={}\nff_speed={}\nff_sound={}\ncolour_correction={}\nframe_blend={}\nblue_filter={}\nwifi={}\nssh={}\nbluetooth={}\nbackdrop={}\nbackdrop_moving={}\nbackdrop_colour={}\nfont={}\n",
        s.cart.as_deref().unwrap_or(""),
        s.cart_platform.map_or(String::new(), platform_key),
        s.brightness,
        s.sunlight,
        s.volume,
        s.volume_hp,
        s.muted as u8,
        s.muted_hp as u8,
        s.clock_set as u8,
        s.utc_offset_min,
        s.ff_speed,
        s.ff_sound as u8,
        s.colour_correction as u8,
        s.frame_blend as u8,
        s.blue_filter as u8,
        s.wifi as u8,
        if s.ssh { "on" } else { "off" },
        if s.bluetooth { "on" } else { "off" },
        s.backdrop.map_or("", BackdropStyle::key),
        s.backdrop_moving as u8,
        BACKDROP_COLOURS[(s.backdrop_colour as usize).min(BACKDROP_COLOURS.len() - 1)],
        s.font.key()
    );
    let mut text = text;
    text += &format!("home_at={}\n", s.home_at);
    text += &format!("syncthing={}\n", if s.syncthing { "on" } else { "off" });
    if let Some(system) = s.system {
        text += &format!("system={}\n", platform_key(system));
    }
    for (platform, stem) in &s.picks {
        if !stem.contains('\n') {
            text += &format!("pick_{}={stem}\n", platform_key(*platform));
        }
    }
    atomic_write(&state_path(root), text.as_bytes())
}

fn parse(text: &str) -> Option<AppState> {
    let mut cart = None;
    let mut cart_platform = None;
    let mut brightness = None;
    let mut sunlight = None;
    let mut volume = None;
    let mut volume_hp = None;
    let mut muted = None;
    let mut muted_hp = None;
    let mut clock_set = None;
    let mut utc_offset_min = None;
    let mut ff_speed = None;
    let mut ff_sound = None;
    let mut colour_correction = None;
    let mut frame_blend = None;
    let mut blue_filter = None;
    let mut wifi = None;
    let mut ssh = None;
    let mut syncthing = None;
    let mut bluetooth = None;
    let mut backdrop = None;
    let mut backdrop_moving = None;
    let mut backdrop_colour = None;
    let mut font = None;
    let mut system = None;
    let mut home_at = None;
    let mut picks = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "cart" => cart = Some(value.to_string()),
            "cart_platform" => cart_platform = platform_value(value),
            "brightness" => brightness = Some(level(value, BRIGHTNESS_MAX)?),
            "sunlight" => sunlight = level(value, SUNLIGHT_MAX),
            "volume" => volume = Some(level(value, VOLUME_MAX)?),
            "volume_hp" => volume_hp = Some(level(value, VOLUME_MAX)?),
            "muted" => muted = Some(level(value, 1)? == 1),
            "muted_hp" => muted_hp = Some(level(value, 1)? == 1),
            "clock_set" => clock_set = Some(level(value, 1)? == 1),
            "utc_offset_min" => utc_offset_min = Some(offset(value)?),
            "ff_speed" => ff_speed = ff_speed_value(value),
            "ff_sound" => ff_sound = flag(value),
            "colour_correction" => colour_correction = flag(value),
            "frame_blend" => frame_blend = flag(value),
            "blue_filter" => blue_filter = flag(value),
            "wifi" => wifi = flag(value),
            "ssh" => ssh = on_off(value),
            "syncthing" => syncthing = on_off(value),
            "bluetooth" => bluetooth = on_off(value),
            "backdrop" => backdrop = BackdropStyle::from_key(value),
            "backdrop_moving" => backdrop_moving = flag(value),
            "backdrop_colour" => backdrop_colour = colour_index(value),
            "font" => font = Font::from_key(value),
            "system" => system = platform_value(value),
            "home_at" => home_at = level(value, 9),
            _ => {
                let pick = key.strip_prefix("pick_").and_then(platform_value);
                if let (Some(platform), false) = (pick, value.is_empty()) {
                    picks.retain(|(p, _)| *p != platform);
                    picks.push((platform, value.to_string()));
                }
            }
        }
    }
    let cart = cart?;
    let fallback = AppState::default();
    Some(AppState {
        cart: (!cart.is_empty()).then_some(cart),
        cart_platform,
        brightness: brightness?,
        sunlight: sunlight.unwrap_or(fallback.sunlight),
        volume: volume?,
        volume_hp: volume_hp.or(volume)?,
        muted: muted?,
        muted_hp: muted_hp.or(muted)?,
        clock_set: clock_set?,
        utc_offset_min: utc_offset_min?,
        ff_speed: ff_speed.unwrap_or(fallback.ff_speed),
        ff_sound: ff_sound.unwrap_or(fallback.ff_sound),
        colour_correction: colour_correction.unwrap_or(fallback.colour_correction),
        frame_blend: frame_blend.unwrap_or(fallback.frame_blend),
        blue_filter: blue_filter.unwrap_or(fallback.blue_filter),
        wifi: wifi.unwrap_or(fallback.wifi),
        ssh: ssh.unwrap_or(fallback.ssh),
        syncthing: syncthing.unwrap_or(fallback.syncthing),
        bluetooth: bluetooth.unwrap_or(fallback.bluetooth),
        backdrop,
        backdrop_moving: backdrop_moving.unwrap_or(fallback.backdrop_moving),
        backdrop_colour: backdrop_colour.unwrap_or(fallback.backdrop_colour),
        font: font.unwrap_or(fallback.font),
        system,
        home_at: home_at.unwrap_or(fallback.home_at),
        picks,
    })
}

fn platform_key(platform: Platform) -> String {
    platform.dir_name().to_ascii_lowercase()
}

fn platform_value(value: &str) -> Option<Platform> {
    Platform::ALL
        .into_iter()
        .find(|p| value.eq_ignore_ascii_case(p.dir_name()))
}

fn offset(value: &str) -> Option<i16> {
    value
        .parse()
        .ok()
        .filter(|n| (UTC_OFFSET_MIN..=UTC_OFFSET_MAX).contains(n))
}

fn ff_speed_value(value: &str) -> Option<u8> {
    value.parse().ok().filter(|n| FF_SPEEDS.contains(n))
}

fn level(value: &str, max: u8) -> Option<u8> {
    value.parse().ok().filter(|n| *n <= max)
}

fn flag(value: &str) -> Option<bool> {
    level(value, 1).map(|n| n == 1)
}

/// A setting written as a word, `on` or `off`.
fn on_off(value: &str) -> Option<bool> {
    match value {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}
