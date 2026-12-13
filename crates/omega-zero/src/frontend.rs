use std::time::{Duration, Instant};

use omega_gfx::{out_h, out_w, Bezel, Compositor, Draw, TexId};
use omega_input::{InputSource, Millis};
use omega_power::{Platform, Power};
use omega_store::Cart;
use omega_ui::{
    bezel_mark_face, chip_face, chip_face_in, chip_shadow_face, chip_shadow_face_in,
    generated_face, lid_shadow_face, mark_height, mark_rect, model_shadow, rim, socket_face,
    wallpaper_face, wears_label, CartFace, CartMeshes, CartModel, UndoFace, BEZEL_FILL,
    SNES_SOCKETS,
};
use omega_ui::{overlay_clear, overlay_face, overlay_path, SHELF_SLOTS};

use crate::face_builder::FaceBuilder;
use crate::frontend::faces::upload_nearest;
use crate::label_cutter::LabelCutter;
use crate::list_view::ListView;
use crate::opening::Facts;
use crate::screens::about::AboutView;
use crate::session::Session;
use crate::shelf_faces::ShelfKey;
use crate::wallpaper;

mod faces;
mod lone;
mod sync_about;
mod sync_background;
mod sync_bar;
mod sync_bluetooth;
mod sync_cheevos;
mod sync_clock;
mod sync_controls;
mod sync_core_picker;
mod sync_disc;
mod sync_state_prompt;
mod sync_home;
mod sync_hud;
mod sync_info;
mod sync_keyboard;
mod sync_labels;
mod sync_link;
mod sync_network;
mod sync_opening;
mod sync_power;
mod sync_settings;
mod sync_shelf_name;
mod sync_start_notice;
mod sync_switcher;
mod sync_systems;
mod sync_top_bar;
mod sync_update;

use lone::Baked;
use sync_about::sync_about;
use sync_background::{sync_background, BackdropTex};
use sync_bar::{sync_bar, BarTexes};
use sync_bluetooth::{sync_bluetooth, BluetoothTexes};
use sync_cheevos::sync_cheevos;
use sync_clock::{sync_clock, Clocks};
use sync_controls::sync_controls;
use sync_core_picker::sync_core_picker;
use sync_disc::{sync_disc, DiscTexes};
use sync_state_prompt::{sync_state_prompt, PromptTexes};
use sync_home::sync_list_panel;
use sync_hud::{sync_hud, HudTexes};
use sync_info::{sync_info, InfoTexes};
use sync_keyboard::{sync_keyboard, KeyboardTexes};
use sync_labels::sync_labels;
use sync_link::{sync_link, LinkTexes};
use sync_network::{sync_network, NetworkTexes};
use sync_opening::{sync_opening, TerminalRows};
use sync_power::{sync_power, PowerPanels};
use sync_settings::{sync_settings, SettingsTexes};
use sync_shelf_name::sync_shelf_name;
use sync_start_notice::sync_start_notice;
use sync_switcher::{sync_switcher, Switcher};
use sync_systems::sync_systems;
use sync_top_bar::{sync_top_bar, TopBarTexes};
use sync_update::sync_update;

const DOZE_TIMEOUT: Duration = Duration::from_secs(180);

/// How many bytes of the faces the label workers hand back are uploaded in one frame, the rest
/// left for the frames after, so a burst of them does not hold a frame up: four Game Boy Advance
/// carts, or a stack of four discs. At sixty frames a second that is still 240 carts a second,
/// well inside the opening a boot plays over the shelf.
const FACE_BYTES_PER_FRAME: usize = 1 << 20;

/// How long a shelf's faces are kept once no screen shows it, so going back and forth between
/// the grid and a system, or between two systems, draws them only once.
const FACES_KEPT: Duration = Duration::from_secs(300);

/// How many shelves keep their faces at most, the one in use among them: the rest give their
/// textures back however recently they were shown.
const SHELVES_KEPT: usize = 3;

/// The shelves whose carts have faces, and when each was last in use; and the textures given
/// back, shrunk to a pixel, for the next shelf's faces to be drawn into.
#[derive(Default)]
struct ShelfFaces {
    kept: Vec<(ShelfKey, Instant)>,
    spare: Vec<TexId>,
}

impl ShelfFaces {
    /// A texture holding `face`: a spare one drawn over, or a new one.
    fn texture(&mut self, compositor: &mut Compositor, face: &CartFace) -> TexId {
        match self.spare.pop() {
            Some(id) => {
                compositor.update_texture(id, face.w, face.h, &face.rgba);
                id
            }
            // a cart's face is pixel art: never smoothed
            None => compositor.create_texture_nearest(face.w, face.h, &face.rgba),
        }
    }
}

/// How many carts past those in view either way have their faces drawn ahead of a scroll.
const FACES_AHEAD: usize = 4;
/// Carts further than this from the picked one give their faces back: past the ones drawn
/// ahead, so a cart scrolled back and forth over the edge is not drawn again each time.
const FACES_KEPT_REACH: usize = SHELF_SLOTS + FACES_AHEAD + 4;

pub struct Frontend {
    session: Session,
    start: Instant,
    last: Instant,
    draws: Vec<Draw>,
    polaroid_texes: Vec<TexId>,
    faces: FaceBuilder,
    /// The faces of the shelves in use, drawn when a shelf is first shown.
    shelf_faces: ShelfFaces,
    /// Draws each cart's face from its label, the scans with no cut yet cut first, for compose
    /// to upload as they come back.
    cutter: LabelCutter,
    /// The link screen's art, LINK panel and bar.
    link: LinkTexes,
    /// The DISC screen's panel and bar.
    disc: DiscTexes,
    prompt: PromptTexes,
    core_asked: Option<String>,
    core_board_tex: Option<TexId>,
    core_lid_tex: Option<TexId>,
    core_built: Option<String>,
    switcher: Switcher,
    clocks: Clocks,
    top_bar: TopBarTexes,
    /// About's modal, baked as one face.
    about: Baked<(AboutView, u8)>,
    settings: SettingsTexes,
    bezel_marks: Vec<BezelMark>,
    overlays: Vec<Overlay>,
    /// The Network modal's own faces.
    network_modal: NetworkTexes,
    /// The Bluetooth modal's own faces.
    bluetooth_modal: BluetoothTexes,
    /// The keyboard's window, field, keys and lit key.
    keyboard: KeyboardTexes,
    info: InfoTexes,
    labels: Baked<(ListView, u8)>,
    update: Baked<(ListView, u8)>,
    list_panel: Baked<(ListView, &'static str, u8)>,
    cheevos: Baked<(ListView, u8)>,
    controls: Baked<(crate::screens::controls::ControlsView, u8)>,
    shelf_name: Baked<(String, u8)>,
    background: Baked<(ListView, u8)>,
    /// The POWER menu's panel and the one shown after its choice.
    power: PowerPanels,
    backdrop: BackdropTex,
    bar: BarTexes,
    /// The gauge's, the toast's and the corner badge's faces.
    hud: HudTexes,
    /// The boot logo's texture while it fades over the shelf.
    boot_logo: Option<TexId>,
    /// The opening's lines while it plays.
    opening: TerminalRows,
    /// The start notice's lines while it is shown.
    start_notice: TerminalRows,
    /// The system and size of the last game picture uploaded, which a SNES or PlayStation
    /// game is laid out by.
    picture: Option<(omega_store::Platform, (u32, u32))>,
    blue: BlueCheck,
}

/// How long the blue light filter's step is kept before the clock is read again, a minute: the
/// filter comes on at most this long after 18:00 and goes off at most this long after 06:00.
/// The switch moving is seen at once.
pub const BLUE_CHECK_MS: Millis = 60 * 1000;

/// The blue light filter's step as last worked out, the switch it was worked out for and when.
/// The switch moving works it out again at once; with the switch off the clock is never read.
#[derive(Default)]
struct BlueCheck {
    step: u8,
    switch: Option<bool>,
    at: Millis,
}

impl BlueCheck {
    fn step(&mut self, app: &crate::app::App) -> u8 {
        let (switch, now) = (app.blue_filter(), app.now());
        let stale = now.saturating_sub(self.at) >= BLUE_CHECK_MS || now < self.at;
        if self.switch != Some(switch) || (switch && stale) {
            self.step = if switch { app.blue_light_step() } else { 0 };
            self.switch = Some(switch);
            self.at = now;
        }
        self.step
    }
}

/// Each cart's generated face for the boot, drawn on as many threads as there are cores, and
/// whether the cart wears a label scan, which the label workers draw it in after.
fn boot_faces(carts: &[&Cart]) -> Vec<(CartFace, bool)> {
    let face = |c: &Cart| (generated_face(c), wears_label(c));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = carts.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = carts
            .chunks(chunk)
            .map(|part| s.spawn(move || part.iter().map(|c| face(c)).collect::<Vec<_>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
}

/// A card's own overlay for one system, read once and checked against each layout it is
/// laid over: one that would hide the game is refused rather than drawn.
struct Overlay {
    platform: omega_store::Platform,
    face: Option<UndoFace>,
    tex: Option<TexId>,
    checked: Vec<([i32; 4], bool)>,
}

/// A console's wordmark, uploaded once for each system and height it has been printed at.
struct BezelMark {
    platform: omega_store::Platform,
    height: u32,
    tex: TexId,
    w: u32,
    h: u32,
}

impl Frontend {
    pub fn boot(platform: Box<dyn Platform>) -> Self {
        let now = Instant::now();
        crate::cheevos::start(platform.root());
        crate::video_mode::read_overlay_pictures(platform.root());
        // the Miyoo A30 draws the NES, SNES and Mega Drive 4:3 at a whole scale of their lines
        if crate::update::on_a30() {
            crate::video_mode::set_tv_shape(crate::video_mode::TvShape::FourThreeWhole);
        }
        let mut session = Session::boot(platform.root().to_path_buf());
        session
            .app_mut()
            .set_power(Power::new(platform, DOZE_TIMEOUT));
        Frontend {
            session,
            start: now,
            last: now,
            draws: Vec::new(),
            polaroid_texes: Vec::new(),
            faces: FaceBuilder::spawn(),
            shelf_faces: ShelfFaces::default(),
            cutter: LabelCutter::spawn(),
            link: LinkTexes::default(),
            disc: DiscTexes::default(),
            prompt: PromptTexes::default(),
            core_asked: None,
            core_board_tex: None,
            core_lid_tex: None,
            core_built: None,
            switcher: Switcher::default(),
            clocks: Clocks::default(),
            blue: BlueCheck::default(),
            top_bar: TopBarTexes::default(),
            about: Baked::default(),
            settings: SettingsTexes::default(),
            bezel_marks: Vec::new(),
            overlays: Vec::new(),
            network_modal: NetworkTexes::default(),
            bluetooth_modal: BluetoothTexes::default(),
            keyboard: KeyboardTexes::default(),
            info: InfoTexes::default(),
            labels: Baked::default(),
            update: Baked::default(),
            list_panel: Baked::default(),
            cheevos: Baked::default(),
            controls: Baked::default(),
            shelf_name: Baked::default(),
            background: Baked::default(),
            power: PowerPanels::default(),
            backdrop: BackdropTex::default(),
            bar: BarTexes::default(),
            hud: HudTexes::default(),
            boot_logo: None,
            opening: TerminalRows::default(),
            start_notice: TerminalRows::default(),
            picture: None,
        }
    }

    /// Puts `logo`, the logo the bootloader left lit, over the shelf's first frames to fade
    /// into it, when the boot has landed on the shelf. It is uploaded at its own size with
    /// NEAREST filtering, as the kit's faces are, so it shows what the bootloader drew pixel for
    /// pixel.
    pub fn show_boot_logo(&mut self, compositor: &mut Compositor, logo: &UndoFace) {
        if !self.session.app().boot_fades() {
            return;
        }
        let tex = upload_nearest(compositor, &mut self.boot_logo, logo);
        self.session.app_mut().set_boot_logo(tex, logo.w, logo.h);
    }

    /// Plays the opening over the shelf's first frames, telling `facts`, when the boot has
    /// landed on the shelf. The boot logo, when it is shown, fades out over its black.
    pub fn start_opening(&mut self, facts: &Facts) {
        self.session.app_mut().start_opening(facts);
    }

    /// The boot without the opening: the shelf comes straight up.
    pub fn start_without_opening(&mut self, facts: &Facts) {
        self.session.app_mut().start_without_opening(facts);
    }

    /// Once the boot logo has faded, its texture shrinks to a pixel and gives its memory back.
    fn drop_boot_logo(&mut self, compositor: &mut Compositor) {
        if self.session.app().boot_logo_alpha().is_some() {
            return;
        }
        if let Some(tex) = self.boot_logo.take() {
            compositor.update_texture(tex, 1, 1, &[0; 4]);
        }
    }

    /// Makes what every shelf draws its carts with: the outlines, the models and the core
    /// picker's parts. The carts' own faces are drawn when their shelf is first shown
    /// (`sync_shelf_faces`).
    pub fn upload_faces(&mut self, compositor: &mut Compositor) {
        self.sync_shelf_faces(compositor);
        // the core picker's parts are pixel art, a texel to an art pixel, kept sharp at 2x
        let mut sprite = |f: CartFace| compositor.create_texture_nearest(f.w, f.h, &f.rgba);
        let sockets = omega_store::Core::ALL
            .iter()
            .map(|c| sprite(socket_face(*c)))
            .collect();
        let chips = omega_store::Core::ALL
            .iter()
            .map(|c| sprite(chip_face(Some(*c))))
            .collect();
        let blank = sprite(chip_face(None));
        let shadows = [sprite(chip_shadow_face()), sprite(lid_shadow_face())];
        let wide = (
            sprite(chip_face_in(SNES_SOCKETS, None)),
            sprite(chip_shadow_face_in(SNES_SOCKETS)),
        );
        let app = self.session.app_mut();
        app.set_core_part_faces(sockets, chips, blank, shadows);
        app.set_chip_faces_for(SNES_SOCKETS, wide.0, wide.1);
        for model in CartModel::ALL {
            let shadow = model_shadow(model);
            let id = compositor.create_texture(shadow.w, shadow.h, &shadow.rgba);
            self.session.app_mut().set_model_shadow(model, id);
        }
        let meshes = CartMeshes::upload(|mesh| compositor.create_mesh(mesh));
        self.session.app_mut().set_cart_meshes(meshes);
        self.upload_wallpaper(compositor);
    }

    fn upload_wallpaper(&mut self, compositor: &mut Compositor) {
        let app = self.session.app();
        let seed = app.wall_secs().unsigned_abs();
        let Some(rgba) = app
            .root()
            .and_then(|root| wallpaper::pick(root, seed))
            .and_then(|path| wallpaper_face(&path))
        else {
            return;
        };
        let id = compositor.create_texture(out_w(), out_h(), &rgba);
        self.session.app_mut().set_wallpaper(id);
    }

    pub fn render(&mut self, compositor: &mut Compositor, window: (u32, u32)) {
        self.compose(compositor);
        compositor.end_frame(window);
    }

    pub fn compose(&mut self, compositor: &mut Compositor) {
        compositor.set_shake(self.session.app().screen_shake());
        compositor.set_screen_power(self.session.app().screen_power());
        compositor.set_frame_blend(self.session.app().frame_blending());
        let blue = self.blue.step(self.session.app());
        compositor.set_blue_light(blue);
        let platform = self.session.app().platform();
        let frame = self.session.frame();
        if let Some(f) = &frame {
            self.picture = Some((platform, f.size()));
        }
        let size = match self.picture {
            Some((p, size)) if p == platform => size,
            _ => platform.picture(),
        };
        let screen = crate::video_mode::screen_for(platform, self.session.app().video_mode, size);
        compositor.set_game_view(screen.view);
        compositor.set_still_view(screen.still);
        let picture = crate::video_mode::picture_rect(platform, screen.view);
        let overlay = self.overlay(platform, picture, compositor);
        let bezel = self.bezel(platform, screen.bands, picture, overlay, compositor);
        compositor.set_bezel(bezel);
        compositor.begin_frame();
        if let Some(frame) = frame {
            compositor.upload_game_sized(&frame, frame.size());
            crate::latency::taken();
        }
        sync_clock(self.session.app_mut(), compositor, &mut self.clocks);
        sync_top_bar(self.session.app_mut(), compositor, &mut self.top_bar);
        sync_about(self.session.app_mut(), compositor, &mut self.about);
        sync_settings(self.session.app_mut(), compositor, &mut self.settings);
        sync_network(self.session.app_mut(), compositor, &mut self.network_modal);
        sync_bluetooth(
            self.session.app_mut(),
            compositor,
            &mut self.bluetooth_modal,
        );
        sync_keyboard(self.session.app_mut(), compositor, &mut self.keyboard);
        sync_info(self.session.app_mut(), compositor, &mut self.info);
        sync_controls(self.session.app_mut(), compositor, &mut self.controls);
        sync_shelf_name(self.session.app_mut(), compositor, &mut self.shelf_name);
        sync_labels(self.session.app_mut(), compositor, &mut self.labels);
        sync_update(self.session.app_mut(), compositor, &mut self.update);
        sync_systems(self.session.app_mut(), compositor);
        sync_list_panel(self.session.app_mut(), compositor, &mut self.list_panel);
        sync_cheevos(self.session.app_mut(), compositor, &mut self.cheevos);
        sync_background(
            self.session.app_mut(),
            compositor,
            &mut self.backdrop,
            &mut self.background,
        );
        sync_power(self.session.app_mut(), compositor, &mut self.power);
        sync_bar(self.session.app_mut(), compositor, &mut self.bar);
        sync_hud(self.session.app_mut(), compositor, &mut self.hud);
        sync_opening(self.session.app_mut(), compositor, &mut self.opening);
        sync_start_notice(self.session.app_mut(), compositor, &mut self.start_notice);
        self.sync_shelf_faces(compositor);
        self.relabel(compositor);
        sync_core_picker(
            self.session.app_mut(),
            compositor,
            &self.faces,
            &mut self.core_asked,
            &mut self.core_board_tex,
            &mut self.core_lid_tex,
            &mut self.core_built,
        );
        sync_link(self.session.app_mut(), compositor, &mut self.link);
        sync_disc(self.session.app_mut(), compositor, &mut self.disc);
        sync_state_prompt(self.session.app_mut(), compositor, &mut self.prompt);
        sync_switcher(
            self.session.app_mut(),
            compositor,
            &mut self.polaroid_texes,
            &mut self.switcher,
        );
        self.drop_boot_logo(compositor);
        self.draws.clear();
        self.session.app().draw(&mut self.draws);
        // on a desktop the computer is online; on the handheld, once Wi-Fi has joined
        crate::cheevos::set_online(cfg!(feature = "host") || self.session.app().online());
        crate::cheevos::overlay(compositor, &mut self.draws);
        compositor.draw_list(&self.draws);
    }

    /// Uploads the faces the label workers have handed back onto the faces their carts are drawn
    /// on, up to [`FACE_BYTES_PER_FRAME`] of them a frame, and asks the workers for the face of
    /// each cart a label arrived for, which comes back in a later frame.
    /// Draws the faces of the carts near the picked one on the shelf in use, as it is
    /// scrolled: those in view that have none at once, in their generated faces, on as many
    /// threads as there are cores, and the few past them on the label workers' threads, so
    /// they are there before they come into view. A cart that wears a label scan is drawn in
    /// it on the label workers after. The carts further away give their textures back: a shelf
    /// of hundreds is never drawn whole, which held the Miyoo A30 up for seconds as it came in.
    /// No label is decoded here, where hundreds would hold a frame up. A shelf no screen has
    /// shown for a while gives its textures back.
    fn sync_shelf_faces(&mut self, compositor: &mut Compositor) {
        let now = Instant::now();
        let in_use = self.session.app().shelf_in_use();
        if let Some(key) = in_use {
            for id in self.session.app_mut().faces_beyond(key, FACES_KEPT_REACH) {
                compositor.update_texture(id, 1, 1, &[0; 4]);
                self.shelf_faces.spare.push(id);
            }
            let faceless = self
                .session
                .app()
                .faceless_near(key, SHELF_SLOTS + FACES_AHEAD);
            let (in_view, ahead): (Vec<_>, Vec<_>) = faceless
                .into_iter()
                .partition(|(_, reach, _)| *reach <= SHELF_SLOTS);
            if !in_view.is_empty() {
                let refs: Vec<&Cart> = in_view.iter().map(|(_, _, c)| c).collect();
                let drawn = boot_faces(&refs);
                for ((i, _, cart), (f, label)) in in_view.iter().zip(&drawn) {
                    let id = self.shelf_faces.texture(compositor, f);
                    if let Some(old) = self.session.app_mut().set_face_at(key, *i, id) {
                        self.shelf_faces.spare.push(old);
                    }
                    if *label && !self.cutter.pending(cart.platform, &cart.stem) {
                        self.cutter.request(cart.clone());
                    }
                }
            }
            for (_, _, cart) in ahead {
                if !self.cutter.pending(cart.platform, &cart.stem) {
                    self.cutter.request(cart);
                }
            }
            self.shelf_faces.kept.retain(|(k, _)| *k != key);
            self.shelf_faces.kept.push((key, now));
        }
        // the oldest first: past the most kept, or unshown too long, a shelf gives its back
        self.shelf_faces.kept.sort_by_key(|(_, at)| *at);
        let mut keep = Vec::new();
        let n = self.shelf_faces.kept.len();
        for (i, (key, at)) in std::mem::take(&mut self.shelf_faces.kept)
            .into_iter()
            .enumerate()
        {
            let stale = Some(key) != in_use
                && (now.duration_since(at) > FACES_KEPT || n - i > SHELVES_KEPT);
            if !stale {
                keep.push((key, at));
                continue;
            }
            for id in self.session.app_mut().take_shelf_faces(key) {
                compositor.update_texture(id, 1, 1, &[0; 4]);
                self.shelf_faces.spare.push(id);
            }
        }
        self.shelf_faces.kept = keep;
    }

    fn relabel(&mut self, compositor: &mut Compositor) {
        let in_use = self.session.app().shelf_in_use();
        for drawn in self.cutter.take(FACE_BYTES_PER_FRAME) {
            let texes = self
                .session
                .app()
                .faces_of_cart(drawn.platform, &drawn.stem);
            let face = &drawn.face;
            // a cart drawn ahead of the shelf's scroll gets its face, if it is still near
            if texes.is_empty() {
                let at = in_use.and_then(|key| {
                    let app = self.session.app();
                    let i = app.wants_face(key, drawn.platform, &drawn.stem, FACES_KEPT_REACH)?;
                    Some((key, i))
                });
                if let Some((key, i)) = at {
                    let id = self.shelf_faces.texture(compositor, face);
                    if let Some(old) = self.session.app_mut().set_face_at(key, i, id) {
                        self.shelf_faces.spare.push(old);
                    }
                }
                continue;
            }
            for tex in texes {
                compositor.update_texture(tex, face.w, face.h, &face.rgba);
            }
            self.drop_core_lid(&drawn.stem);
        }
        for (cart, _) in self.session.app_mut().take_stale_faces() {
            self.cutter.request(cart);
        }
    }

    /// Drops the core picker's lid when it was made for the cart `stem`, whose face has just
    /// been drawn again, so the picker asks for it anew.
    fn drop_core_lid(&mut self, stem: &str) {
        if [&self.core_asked, &self.core_built]
            .iter()
            .any(|s| s.as_deref() == Some(stem))
        {
            self.core_asked = None;
            self.core_built = None;
        }
    }

    /// The console's body for the bands the picture leaves, rimmed in black where they meet
    /// it, with its wordmark printed on the deepest band that runs the width of the canvas.
    fn bezel(
        &mut self,
        platform: omega_store::Platform,
        bands: Vec<[f32; 4]>,
        picture: [f32; 4],
        overlay: Option<TexId>,
        compositor: &mut Compositor,
    ) -> Option<Bezel> {
        if overlay.is_some() {
            return Some(Bezel {
                bands,
                fill: BEZEL_FILL,
                rims: Vec::new(),
                marks: Vec::new(),
                overlay,
            });
        }
        if bands.is_empty() {
            return None;
        }
        let rims = bands.iter().filter_map(|b| rim(*b, picture).1).collect();
        let printed = bands
            .iter()
            .copied()
            .filter(|b| b[2] >= out_w() as f32)
            .max_by(|a, b| a[3].total_cmp(&b[3]))
            .map(|b| rim(b, picture).0);
        let marks = printed
            .and_then(|band| {
                let m = self.bezel_mark(platform, mark_height(band[3]), compositor)?;
                Some((m.tex, mark_rect(band, m.w, m.h)))
            })
            .into_iter()
            .collect();
        Some(Bezel {
            bands,
            fill: BEZEL_FILL,
            rims,
            marks,
            overlay: None,
        })
    }

    fn overlay(
        &mut self,
        platform: omega_store::Platform,
        picture: [f32; 4],
        compositor: &mut Compositor,
    ) -> Option<TexId> {
        let at = match self.overlays.iter().position(|o| o.platform == platform) {
            Some(at) => at,
            None => {
                let face = self
                    .session
                    .app()
                    .root()
                    .and_then(|root| overlay_face(root, platform));
                self.overlays.push(Overlay {
                    platform,
                    face,
                    tex: None,
                    checked: Vec::new(),
                });
                self.overlays.len() - 1
            }
        };
        let root = self.session.app().root().map(|r| r.to_path_buf());
        let o = &mut self.overlays[at];
        let face = o.face.as_ref()?;
        let key = picture.map(|v| v.round() as i32);
        let clear = match o.checked.iter().find(|(k, _)| *k == key) {
            Some((_, clear)) => *clear,
            None => {
                let clear = overlay_clear(&face.rgba, face.w, face.h, picture);
                if !clear {
                    let path = root.map(|r| overlay_path(&r, platform));
                    eprintln!(
                        "omega-zero: overlay: {} covers the game at {picture:?}, so it is not drawn",
                        path.map_or_else(String::new, |p| p.display().to_string())
                    );
                }
                o.checked.push((key, clear));
                clear
            }
        };
        if !clear {
            return None;
        }
        if o.tex.is_none() {
            o.tex = Some(compositor.create_texture(face.w, face.h, &face.rgba));
        }
        o.tex
    }

    fn bezel_mark(
        &mut self,
        platform: omega_store::Platform,
        height: u32,
        compositor: &mut Compositor,
    ) -> Option<&BezelMark> {
        let known = self
            .bezel_marks
            .iter()
            .position(|m| m.platform == platform && m.height == height);
        let at = match known {
            Some(at) => at,
            None => {
                let face = bezel_mark_face(platform, height)?;
                self.bezel_marks.push(BezelMark {
                    platform,
                    height,
                    tex: compositor.create_texture(face.w, face.h, &face.rgba),
                    w: face.w,
                    h: face.h,
                });
                self.bezel_marks.len() - 1
            }
        };
        self.bezel_marks.get(at)
    }

    pub fn drive_emulator(&mut self) {
        self.session.set_driven(true);
    }

    pub fn step_emulator(&self, present: Duration, timeout: Duration) -> bool {
        self.session.step_emulator(present, timeout)
    }

    pub fn advance(&mut self, input: &mut dyn InputSource) {
        let now = self.now();
        let events = input.poll(now);
        self.session.feed(events, now);
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        self.session.update(dt);
    }

    pub fn app(&self) -> &crate::app::App {
        self.session.app()
    }

    pub fn app_mut(&mut self) -> &mut crate::app::App {
        self.session.app_mut()
    }

    pub fn core_settling(&self) -> bool {
        self.session.core_settling()
    }

    /// Whether the worker threads have handed back all they were asked for: the core picker's
    /// faces for the cart the shelf is on, and every face asked of the label workers. compose
    /// takes them in.
    pub fn settled(&self) -> bool {
        self.core_asked == self.core_built && !self.drawing_labels() && !self.core_settling()
    }

    /// Whether a face asked of the label workers has yet to come back, or to be uploaded.
    pub fn drawing_labels(&self) -> bool {
        !self.cutter.idle()
    }

    pub fn advance_at(&mut self, input: &mut dyn InputSource, now: Millis, dt: f32) {
        let events = input.poll(now);
        self.session.feed(events, now);
        self.session.update(dt);
    }

    fn now(&self) -> Millis {
        self.start.elapsed().as_millis() as Millis
    }

    pub fn powering_off(&self) -> bool {
        self.session.app().ready_to_power_off()
    }

    pub fn restarting(&self) -> bool {
        self.session.app().ready_to_restart()
    }

    pub fn restart(&mut self) {
        self.session.app_mut().restart();
    }

    pub fn poweroff(&mut self) {
        self.session.app_mut().poweroff();
    }

    /// Whether a game is in the handheld that runs in an emulator of its own, for omega-zero
    /// to leave so that it can.
    pub fn handing_over(&self) -> bool {
        self.session.app().handoff().is_some()
    }

    /// Writes what `launch_frontend.sh` is to run once omega-zero has left. False when it could
    /// not be, the cart coming back out instead.
    pub fn hand_over(&mut self) -> bool {
        self.session.app_mut().hand_over()
    }

    /// An update is unpacked and waiting, for omega-zero to leave so `launch_frontend.sh` can
    /// put it in place.
    pub fn updating(&self) -> bool {
        self.session.app().update_ready()
    }

    /// Settles the saves and the state to the card before leaving for an update.
    pub fn leave_for_update(&mut self) {
        self.session.app_mut().leave_for_update();
    }
}
