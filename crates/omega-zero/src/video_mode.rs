use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use omega_gfx::{canvas, Canvas, Filter, GameView, SCALE, SRC_H, SRC_W, WHOLE_TEXTURE};
use omega_store::{ini, Platform};

pub const VIDEO_MODE_FILE: &str = "Config/video_mode.ini";

const _: () = assert!(
    SRC_W == omega_retro::GBA_W && SRC_H == omega_retro::GBA_H,
    "the handheld layouts are not drawn for the GBA screen a Game Boy picture is centred in"
);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum VideoMode {
    #[default]
    Actual,
    Stretch,
}

impl VideoMode {
    pub fn as_str(self) -> &'static str {
        match self {
            VideoMode::Actual => "actual",
            VideoMode::Stretch => "stretch",
        }
    }

    pub fn parse(s: &str) -> Option<VideoMode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "actual" => Some(VideoMode::Actual),
            "stretch" => Some(VideoMode::Stretch),
            _ => None,
        }
    }
}

/// Where an overlay puts the game, read from beside it: `Overlays/<system>/<w>x<h>.ini`, its
/// `x`, `y`, `w` and `h` in the canvas's pixels, as RetroArch's custom viewport for the overlay
/// says them. With one, the game is drawn there on that canvas, whatever its picture mode, so
/// an overlay made for RetroArch frames it as it was made to. Its `grid`, from 0 to 1, draws a
/// dot-matrix grid, that dark, between the game's pixels, for an overlay whose picture has none.
static OVERLAY_PICTURES: RwLock<Vec<OverlayPicture>> = RwLock::new(Vec::new());

/// A system's overlay picture on the canvas of that size, and its grid's darkness.
type OverlayPicture = (Platform, (u32, u32), [f32; 4], u8);

/// Reads every overlay's picture on the card at `root`, for every canvas.
pub fn read_overlay_pictures(root: &Path) {
    let mut found = Vec::new();
    for platform in Platform::ALL {
        for c in Canvas::ALL {
            let file = format!("Overlays/{}/{}x{}.ini", platform.dir_name(), c.w, c.h);
            let keys = ini::read(root, &file);
            if let Some(rect) = parse_picture(&keys, c) {
                let grid = parse_grid(&keys);
                eprintln!("omega-zero: overlay: {file} puts the game at {rect:?}, grid {grid}%");
                found.push((platform, (c.w, c.h), rect, grid));
            }
        }
    }
    if let Ok(mut pictures) = OVERLAY_PICTURES.write() {
        *pictures = found;
    }
}

/// The picture `keys` say, when it is whole and on canvas `c`.
pub fn parse_picture(
    keys: &std::collections::HashMap<String, String>,
    c: Canvas,
) -> Option<[f32; 4]> {
    let num = |k: &str| keys.get(k)?.trim().parse::<f32>().ok();
    let rect = [num("x")?, num("y")?, num("w")?, num("h")?];
    let fits = rect[0] >= 0.0
        && rect[1] >= 0.0
        && rect[2] > 0.0
        && rect[3] > 0.0
        && rect[0] + rect[2] <= c.w as f32
        && rect[1] + rect[3] <= c.h as f32;
    fits.then_some(rect)
}

/// How dark `keys`' grid is, in hundredths: none unless it says one between 0 and 1.
pub fn parse_grid(keys: &std::collections::HashMap<String, String>) -> u8 {
    keys.get("grid")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|g| g.is_finite())
        .map_or(0, |g| (g.clamp(0.0, 1.0) * 100.0).round() as u8)
}

fn overlay_picture(c: Canvas, platform: Platform) -> Option<([f32; 4], u8)> {
    let pictures = OVERLAY_PICTURES.read().ok()?;
    pictures
        .iter()
        .find(|(p, size, _, _)| *p == platform && *size == (c.w, c.h))
        .map(|(_, _, rect, grid)| (*rect, *grid))
}

/// The game in `rect` on canvas `c`: a Game Boy's own window of the texture, or a console's
/// whole frame, through the sharp filter, at the scale the rect makes, with a grid `grid`
/// hundredths dark between its pixels.
pub fn placed(c: Canvas, platform: Platform, rect: [f32; 4], grid: u8) -> Screen {
    let uv = if is_console(platform) {
        WHOLE_TEXTURE
    } else {
        source_rect(platform, VideoMode::Stretch)
    };
    let view = GameView {
        rect,
        uv,
        filter: match grid {
            0 => Filter::Sharp,
            dark => Filter::Grid(dark),
        },
    };
    Screen {
        view,
        still: view,
        bands: around(c, rect),
    }
}

pub fn video_mode_for(root: &Path, stem: &str) -> VideoMode {
    ini::value(root, VIDEO_MODE_FILE, stem)
        .as_deref()
        .and_then(VideoMode::parse)
        .unwrap_or_default()
}

pub fn write_video_mode(root: &Path, stem: &str, mode: VideoMode) -> std::io::Result<()> {
    ini::write(root, VIDEO_MODE_FILE, stem, mode.as_str())
}

/// The part of the game texture a picture mode shows: a Game Boy game's own window when it is
/// stretched, otherwise all of it. A SNES or PlayStation picture fills the texture, which takes
/// each frame's size.
pub fn source_rect(platform: Platform, mode: VideoMode) -> [f32; 4] {
    if is_console(platform) {
        return WHOLE_TEXTURE;
    }
    let (w, h) = platform.picture();
    if mode == VideoMode::Actual || (w, h) == (SRC_W, SRC_H) || w > SRC_W || h > SRC_H {
        return WHOLE_TEXTURE;
    }
    let x = SRC_W.saturating_sub(w) / 2;
    let y = SRC_H.saturating_sub(h) / 2;
    [
        x as f32 / SRC_W as f32,
        y as f32 / SRC_H as f32,
        w as f32 / SRC_W as f32,
        h as f32 / SRC_H as f32,
    ]
}

/// How the game sits on the canvas for one picture mode: the live view, the view a save
/// state's screenshot is shown in, and the bands of canvas the picture leaves for the
/// console's body.
#[derive(Clone, PartialEq, Debug)]
pub struct Screen {
    pub view: GameView,
    pub still: GameView,
    pub bands: Vec<[f32; 4]>,
}

pub fn screen(platform: Platform, mode: VideoMode) -> Screen {
    screen_on(canvas(), platform, mode)
}

/// The screen for a game whose last picture was `frame` pixels wide and high. Only a SNES or
/// PlayStation game's layout follows its frames; a handheld's is always the GBA screen's.
pub fn screen_for(platform: Platform, mode: VideoMode, frame: (u32, u32)) -> Screen {
    screen_on_frame(canvas(), platform, mode, frame)
}

/// Whether `platform` is a console played on a television, whose pictures come in every size
/// and are laid out by their own, rather than a handheld drawn for the GBA's screen.
fn is_console(platform: Platform) -> bool {
    // the DS is never drawn here, its emulator draws itself; laid out as a console if it is
    matches!(
        platform,
        Platform::Nes | Platform::Snes | Platform::Md | Platform::Ps1 | Platform::Nds
    )
}

/// The GBA frame at three panel pixels to a game pixel, which every canvas but 640x480 holds.
const FRAME: (f32, f32) = ((SRC_W * SCALE) as f32, (SRC_H * SCALE) as f32);

/// Above this much spare height the frame stops sitting on the top edge and stands a little
/// above the middle, as a screen does in a console's face.
const TOP_ROOM: f32 = 120.0;

/// The screen on canvas `c` before a game has drawn: a SNES or PlayStation game is laid out for
/// its system's usual picture.
pub fn screen_on(c: Canvas, platform: Platform, mode: VideoMode) -> Screen {
    screen_on_frame(c, platform, mode, platform.picture())
}

/// The screen on canvas `c` for a game whose last picture was `frame`.
pub fn screen_on_frame(
    c: Canvas,
    platform: Platform,
    mode: VideoMode,
    frame: (u32, u32),
) -> Screen {
    if let Some((rect, grid)) = overlay_picture(c, platform) {
        return placed(c, platform, rect, grid);
    }
    if is_console(platform) {
        return console_screen(c, platform, mode, frame);
    }
    let uv = source_rect(platform, mode);
    let actual = source_rect(platform, VideoMode::Actual);
    let (cw, ch) = (c.w as f32, c.h as f32);
    if cw >= FRAME.0 && ch >= FRAME.1 {
        let spare = ch - FRAME.1;
        let top = if spare < TOP_ROOM {
            0.0
        } else {
            (spare * 3.0 / 8.0).round()
        };
        let rect = [(cw - FRAME.0) / 2.0, top, FRAME.0, FRAME.1];
        return Screen {
            view: lcd(rect, uv),
            still: lcd(rect, actual),
            bands: around(c, rect),
        };
    }
    match platform {
        Platform::Gba
        | Platform::Nes
        | Platform::Snes
        | Platform::Md
        | Platform::Ps1
        | Platform::Nds
        | Platform::Pico8
        | Platform::Ports => {
            let h = (cw * SRC_H as f32 / SRC_W as f32).round();
            let view = GameView {
                rect: [0.0, 0.0, cw, h],
                uv: actual,
                filter: Filter::Sharp,
            };
            Screen {
                view,
                still: view,
                bands: around(c, view.rect),
            }
        }
        Platform::Gb | Platform::Gbc => {
            let whole = [(cw - FRAME.0) / 2.0, (ch - FRAME.1) / 2.0, FRAME.0, FRAME.1];
            let view = match mode {
                VideoMode::Actual => lcd(whole, actual),
                VideoMode::Stretch => lcd([0.0, 0.0, cw, ch], uv),
            };
            Screen {
                view,
                still: lcd(whole, actual),
                bands: around(c, view.rect),
            }
        }
    }
}

fn lcd(rect: [f32; 4], uv: [f32; 4]) -> GameView {
    GameView {
        rect,
        uv,
        filter: Filter::Lcd3x,
    }
}

/// The SNES's lines are 256 pixels wide, its hi-res modes' 512 pixels half as wide each.
const SNES_W: f32 = 256.0;

/// A SNES or PlayStation game on a television's screen, centred with the console's body around
/// it, every frame size drawn through the sharp filter into the same rect.
///
/// The SNES at its actual size keeps its pixels square. Across 720x720 it fills the width,
/// 2.8125x: 720x630, 720x672 for a game showing its overscan, through the sharp filter so the
/// scale that is not a whole number does not shimmer. Where that is too tall, 640x480 and
/// 720x480, it is twice its 256 pixels and its lines, 512x448 (512x478). A hi-res frame, 512
/// pixels a line, or an interlaced one, twice the lines, fills the same rect. Stretched, the
/// SNES takes a television's 4:3, as large as the canvas holds.
///
/// The NES and the Mega Drive at their actual size are laid out as the SNES is, 256 and 320
/// pixels a line: 512x480 and 640x448 on 640x480, 720x675 and 720x504 across 720x720.
///
/// The PlayStation at its actual size is that 4:3: 640x480 on 640x480, where its usual 320x240
/// is exactly 2x, centred on 720x480, and 720x540 across 720x720. Stretched, it fills the
/// canvas.
fn console_screen(c: Canvas, platform: Platform, mode: VideoMode, frame: (u32, u32)) -> Screen {
    console_screen_shaped(c, platform, mode, frame, tv_shape())
}

/// How the NES, the SNES and the Mega Drive are drawn at their actual size.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TvShape {
    /// Square pixels, as `console_screen` says.
    #[default]
    Square,
    /// A television's 4:3, its lines at a whole scale: as high as a whole number of its lines
    /// the canvas holds, as wide as 4:3 makes that (the Miyoo A30's).
    FourThreeWhole,
}

static FOUR_THREE_WHOLE: AtomicBool = AtomicBool::new(false);

/// Sets how this handheld draws the NES, the SNES and the Mega Drive at their actual size.
pub fn set_tv_shape(shape: TvShape) {
    FOUR_THREE_WHOLE.store(shape == TvShape::FourThreeWhole, Ordering::Relaxed);
}

pub fn tv_shape() -> TvShape {
    if FOUR_THREE_WHOLE.load(Ordering::Relaxed) {
        TvShape::FourThreeWhole
    } else {
        TvShape::Square
    }
}

/// `console_screen` with the NES, SNES and Mega Drive drawn in `shape` at their actual size.
pub fn console_screen_shaped(
    c: Canvas,
    platform: Platform,
    mode: VideoMode,
    frame: (u32, u32),
    shape: TvShape,
) -> Screen {
    let (cw, ch) = (c.w as f32, c.h as f32);
    let tv = |none| four_three_whole(cw, ch, lines_or(frame.1, none));
    let (w, h) = match (platform, mode, shape) {
        (Platform::Snes | Platform::Md, VideoMode::Actual, TvShape::FourThreeWhole) => tv(224),
        (Platform::Nes, VideoMode::Actual, TvShape::FourThreeWhole) => tv(240),
        (Platform::Snes, VideoMode::Actual, _) => snes_whole(cw, ch, frame.1),
        (Platform::Nes, VideoMode::Actual, _) => whole(cw, ch, NES_W, lines_or(frame.1, 240)),
        (Platform::Md, VideoMode::Actual, _) => whole(cw, ch, MD_W, lines_or(frame.1, 224)),
        (Platform::Ps1, VideoMode::Stretch, _) => (cw, ch),
        _ => four_three(cw, ch),
    };
    let rect = [((cw - w) / 2.0).round(), ((ch - h) / 2.0).round(), w, h];
    let view = GameView {
        rect,
        uv: WHOLE_TEXTURE,
        filter: Filter::Sharp,
    };
    Screen {
        view,
        still: view,
        bands: around(c, rect),
    }
}

/// The SNES picture with square pixels for a frame `lines` high: across the canvas's whole
/// width where its height holds that, otherwise at the largest whole scale it holds. An
/// interlaced frame's lines count as the half they each are of the picture.
fn snes_whole(cw: f32, ch: f32, lines: u32) -> (f32, f32) {
    whole(cw, ch, SNES_W, lines_or(lines, 224))
}

/// The NES's lines are 256 pixels wide; the Mega Drive's 320, its 256-pixel mode stretched to
/// them as a television does.
const NES_W: f32 = 256.0;
const MD_W: f32 = 320.0;

/// A frame's `lines`, `none` before there is one, an interlaced frame's as the half they are.
fn lines_or(lines: u32, none: u32) -> f32 {
    (match lines {
        0 => none,
        l if l > 256 => l / 2,
        l => l,
    }) as f32
}

/// A picture `width` pixels by `lines` with square pixels: across the canvas's whole width
/// where its height holds that, otherwise at the largest whole scale it holds.
fn whole(cw: f32, ch: f32, width: f32, lines: f32) -> (f32, f32) {
    let across = (lines * cw / width).round();
    if across <= ch {
        return (cw, across);
    }
    let scale = (cw / width).min(ch / lines).floor().max(1.0);
    let (w, h) = (width * scale, lines * scale);
    if w <= cw && h <= ch {
        (w, h)
    } else {
        four_three(cw, ch)
    }
}

/// A 4:3 picture of `lines` at the largest whole scale of them whose 4:3 width the canvas
/// holds: 224 lines on 640x480 are 597x448, 240 lines 640x480.
fn four_three_whole(cw: f32, ch: f32, lines: f32) -> (f32, f32) {
    let mut scale = (ch / lines).floor().max(1.0);
    while scale > 1.0 && (lines * scale * 4.0 / 3.0).round() > cw {
        scale -= 1.0;
    }
    let h = lines * scale;
    let w = (h * 4.0 / 3.0).round();
    if w <= cw && h <= ch {
        (w, h)
    } else {
        four_three(cw, ch)
    }
}

/// The largest 4:3 rect the canvas holds.
fn four_three(cw: f32, ch: f32) -> (f32, f32) {
    if cw * 3.0 > ch * 4.0 {
        ((ch * 4.0 / 3.0).round(), ch)
    } else {
        (cw, (cw * 3.0 / 4.0).round())
    }
}

/// The parts of the canvas outside `r`.
fn around(c: Canvas, r: [f32; 4]) -> Vec<[f32; 4]> {
    let (cw, ch) = (c.w as f32, c.h as f32);
    let (x0, y0) = (r[0].max(0.0), r[1].max(0.0));
    let (x1, y1) = ((r[0] + r[2]).min(cw), (r[1] + r[3]).min(ch));
    [
        [0.0, 0.0, cw, y0],
        [0.0, y1, cw, ch - y1],
        [0.0, y0, x0, y1 - y0],
        [x1, y0, cw - x1, y1 - y0],
    ]
    .into_iter()
    .filter(|b| b[2] > 0.0 && b[3] > 0.0)
    .collect()
}

/// Where the game's own picture lands on the canvas in `view`: the whole frame for a GBA
/// game, and only its 160x144 window for a Game Boy one, whose frame is bordered.
pub fn picture_rect(platform: Platform, view: GameView) -> [f32; 4] {
    let window = source_rect(platform, VideoMode::Stretch);
    let [rx, ry, rw, rh] = view.rect;
    let [u, v, uw, vh] = view.uv;
    let x0 = rx + (window[0] - u) / uw * rw;
    let y0 = ry + (window[1] - v) / vh * rh;
    let x1 = rx + (window[0] + window[2] - u) / uw * rw;
    let y1 = ry + (window[1] + window[3] - v) / vh * rh;
    [x0, y0, x1 - x0, y1 - y0]
}
