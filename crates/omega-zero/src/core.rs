use std::path::{Path, PathBuf};

use omega_gfx::{canvas, Canvas};
use omega_retro::{LibretroCore, MockCore, RetroCore};
use omega_store::Core;

use crate::root;

const CORE_ENV: &str = "OMEGA_CORE";

pub fn dylib_name(core: Core) -> String {
    format!(
        "{}_libretro.{}",
        core.library(),
        std::env::consts::DLL_EXTENSION
    )
}

fn candidates(root: &Path, core: Core) -> Vec<PathBuf> {
    if let Some(named) = std::env::var_os(CORE_ENV) {
        return vec![PathBuf::from(named)];
    }
    let name = dylib_name(core);
    let mut paths = vec![root.join("System").join(&name)];
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        paths.push(dir.join(&name));
        paths.push(dir.join("vendor").join(&name));
    }
    paths.push(Path::new("vendor").join(&name));
    paths
}

pub struct Opened {
    pub core: Box<dyn RetroCore>,
    pub named: bool,
}

/// What a game is opened with besides its core: a handheld's link cable mode, its screen's
/// colour correction, the player it is on a cable and whether it is a Game Boy game. A SNES or
/// PlayStation game has none of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setup<'a> {
    Handheld {
        serial: &'a str,
        colour: bool,
        link: Option<u8>,
        game_boy: bool,
    },
    Console,
}

impl<'a> Setup<'a> {
    /// The serial mode, colour correction and cable player the core's options are set from.
    fn handheld(self) -> (&'a str, bool, Option<u8>) {
        match self {
            Setup::Handheld {
                serial,
                colour,
                link,
                ..
            } => (serial, colour, link),
            Setup::Console => ("auto", false, None),
        }
    }
}

/// Opens `core` for a game, from the content root's System folder or beside omega-zero, with the
/// options omega-zero sets on it; the mock test pattern when it is nowhere.
pub fn open(root: &Path, core: Core, setup: Setup) -> Opened {
    let paths = candidates(root, core);
    match open_named(root, core, setup, &paths) {
        Some(core) => Opened { core, named: true },
        None => {
            report_missing(core, &paths);
            Opened {
                core: Box::new(stand_in(core)),
                named: false,
            }
        }
    }
}

/// The mock test pattern that stands in for a core that is nowhere, drawing its system's usual
/// picture, so a SNES or PlayStation game without its core is still laid out as one.
fn stand_in(core: Core) -> MockCore {
    match core {
        Core::Mgba | Core::Gpsp | Core::Armgba | Core::Gambatte => MockCore::new(),
        Core::Snes9x | Core::Supafaust => MockCore::sized(256, 224),
        Core::Fceumm | Core::Nestopia => MockCore::sized(256, 240),
        Core::Picodrive | Core::GenesisPlusGx => MockCore::sized(320, 224),
        Core::Pico8 => MockCore::sized(128, 128),
        Core::PcsxRearmed => MockCore::sized(320, 240),
        Core::Dsperate => MockCore::sized(256, 384),
        Core::PortMaster => MockCore::sized(640, 480),
    }
}

/// `open` for a handheld game.
pub fn open_core(root: &Path, core: Core, serial: &str, colour: bool, link: Option<u8>) -> Opened {
    open(
        root,
        core,
        Setup::Handheld {
            serial,
            colour,
            link,
            game_boy: false,
        },
    )
}

pub fn open_core_for(
    root: &Path,
    core: Core,
    serial: &str,
    colour: bool,
    paths: &[PathBuf],
) -> Box<dyn RetroCore> {
    let setup = Setup::Handheld {
        serial,
        colour,
        link: None,
        game_boy: false,
    };
    open_named(root, core, setup, paths).unwrap_or_else(|| {
        report_missing(core, paths);
        Box::new(stand_in(core))
    })
}

fn open_named(
    root: &Path,
    core: Core,
    setup: Setup,
    paths: &[PathBuf],
) -> Option<Box<dyn RetroCore>> {
    let bios = root::bios_dir(root);
    let saves = root::saves_dir(root);
    let (serial, colour, link) = setup.handheld();
    let game_boy = match setup {
        Setup::Handheld { game_boy, .. } => game_boy_options(core, game_boy, canvas()),
        Setup::Console => Vec::new(),
    };
    for path in paths {
        if !path.exists() {
            continue;
        }
        // the options are there before the core starts, for one that reads them as it does
        let mut options = core_options(core, serial, root::has_real_bios(root), colour);
        options.retain(|(key, _)| game_boy.iter().all(|(k, _)| k != key));
        options.extend(game_boy.iter().map(|(k, v)| (*k, v.to_string())));
        let early: Vec<(&str, &str)> = options.iter().map(|(k, v)| (*k, v.as_str())).collect();
        match LibretroCore::open_with_options(path, &bios, &saves, &early) {
            Ok(mut opened) => {
                apply_core_options(&mut opened, core, serial, root::has_real_bios(root), colour);
                for (key, value) in game_boy {
                    opened.set_option(key, value);
                }
                if let Some(player) = link {
                    apply_link_options(&mut opened, core, player);
                }
                eprintln!("omega-zero: core {}", path.display());
                return Some(Box::new(opened));
            }
            Err(e) => eprintln!("omega-zero: {}: {e}", path.display()),
        }
    }
    None
}

fn report_missing(core: Core, paths: &[PathBuf]) {
    eprintln!(
        "omega-zero: no {} core found, running the mock test pattern instead. Looked in: {}",
        core.as_str(),
        paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// The option that sets the sunlight a solar sensor cartridge sees, 0 to 10, on a core that
/// emulates the sensor: mGBA and armGBA. gpSP has none.
pub fn solar_option(which: Core, level: u8) -> Option<(&'static str, String)> {
    let key = match which {
        Core::Mgba => "mgba_solar_sensor_level",
        Core::Armgba => "arq_gba_solar_sensor",
        _ => return None,
    };
    Some((key, level.min(omega_store::SUNLIGHT_MAX).to_string()))
}

pub fn colour_option(which: Core, on: bool) -> Option<(&'static str, &'static str)> {
    match which {
        Core::Mgba => Some(("mgba_color_correction", if on { "Auto" } else { "OFF" })),
        Core::Gpsp => Some((
            "gpsp_color_correction",
            if on { "enabled" } else { "disabled" },
        )),
        // cores/armgba/emellie-gba-colours.patch darkens it to mGBA's
        Core::Armgba => Some((
            "arq_gba_color_correction",
            if on { "enabled" } else { "disabled" },
        )),
        Core::Gambatte => Some((
            "gambatte_gbc_color_correction",
            if on { "GBC only" } else { "disabled" },
        )),
        Core::Snes9x
        | Core::Supafaust
        | Core::PcsxRearmed
        | Core::Dsperate
        | Core::Picodrive
        | Core::GenesisPlusGx
        | Core::Fceumm
        | Core::Nestopia
        | Core::Pico8
        | Core::PortMaster => None,
    }
}

/// What a Game Boy game, one of Games/GB, is played with over the handhelds' options: mGBA plays
/// it as the original Game Boy, never as the Super Game Boy whose colours a game such as Kirby's
/// Dream Land 2 sends it, in Gambatte's TI-83 Legacy palette, which
/// cores/mgba/ti83-legacy-palette.patch adds. A Game Boy Color game keeps its own colours.
///
/// On a 640x480 screen a Game Boy game is drawn in Gambatte's TWB64 117 (Silver Shiro) instead,
/// on mGBA as on Gambatte: the patch adds it to mGBA too. Gambatte colours only a game without
/// colours of its own, so it takes the palette whatever the folder.
pub fn game_boy_options(
    which: Core,
    game_boy: bool,
    canvas: Canvas,
) -> Vec<(&'static str, &'static str)> {
    let silver = canvas == Canvas::FOUR_THREE;
    match which {
        Core::Mgba if game_boy => vec![
            ("mgba_gb_model", "Game Boy"),
            ("mgba_gb_colors_preset", "0"),
            (
                "mgba_gb_colors",
                if silver {
                    "Silver Shiro"
                } else {
                    "TI-83 Legacy"
                },
            ),
        ],
        Core::Gambatte if silver => vec![
            ("gambatte_gb_internal_palette", "TWB64 - Pack 2"),
            ("gambatte_gb_palette_twb64_2", "TWB64 117 - Silver Shiro"),
        ],
        _ => Vec::new(),
    }
}

pub fn apply_link_options(core: &mut LibretroCore, which: Core, player: u8) {
    if which != Core::Mgba {
        return;
    }
    core.set_option("mgba_link", "on");
    core.set_option("mgba_link_player", &player.to_string());
    eprintln!("omega-zero: core: link mode on, player {player}");
}

pub fn apply_core_options(
    core: &mut LibretroCore,
    which: Core,
    serial: &str,
    bios: bool,
    colour: bool,
) {
    for (key, value) in core_options(which, serial, bios, colour) {
        core.set_option(key, &value);
    }
}

/// Every option omega-zero sets on `which`, in the order it sets them, each spelt as that core
/// declares it. `serial`, the BIOS and `colour` only reach the handhelds' cores.
///
/// Frame skipping is asked for wherever the core has it, so fast-forward can skip frames by
/// reporting an underrun: mGBA and gpSP name it `_frameskip`, pcsx_rearmed
/// `_frameskip_type`; Snes9x has none and skips a frame the frontend says not to draw, and
/// Supafaust skips none. The SNES picture is kept to its 224 lines rather than the 239 a few
/// games show, so it is exactly twice that on every canvas. Supafaust is left to run its
/// threads wherever the system puts them: by itself it would pin the emulator thread to the
/// second CPU and its PPU thread to the first, where the render thread and the kernel's
/// interrupts run. Gambatte draws a Game Boy game, one without colours of its own, in its
/// Special 4 (TI-83 Legacy) palette (TWB64 117 on a 640x480 screen: `game_boy_options`), and
/// has no Super Game Boy to take a game's colours from.
/// The PlayStation runs its own BIOS from BIOS/ when one is there and its
/// built-in one otherwise, and keeps memory card 1 as the game's save, in Saves/PS1; the
/// second card, which pcsx_rearmed would keep in a file of its own in Saves, is left out.
/// mGBA has no Game Boy Player, so a game made for one plays as on a handheld.
/// PicoDrive and Genesis Plus GX skip frames as mGBA does; FCEUmm and Nestopia have no skipping.
/// armGBA has no frame skipping and no link here: its link mode is off, so `serial` never reaches
/// it; it boots a real BIOS through its intro, else its own BIOS straight into the game.
pub fn core_options(
    which: Core,
    serial: &str,
    bios: bool,
    colour: bool,
) -> Vec<(&'static str, String)> {
    let mut set: Vec<(&'static str, String)> = Vec::new();
    let mut put = |key: &'static str, value: &str| set.push((key, value.to_string()));
    match which {
        Core::Mgba => {
            put("mgba_frameskip", "auto");
            put("mgba_sgb_borders", "OFF");
            put("mgba_gb_colors_preset", "1");
            put("mgba_gb_colors", "GBC Dark Green →A");
            // no Game Boy Player: games play as on a handheld
            put("mgba_force_gbp", "OFF");
        }
        Core::Gpsp => {
            put("gpsp_frameskip", "auto");
            put("gpsp_serial", serial);
            if bios {
                put("gpsp_boot_mode", "bios");
            }
        }
        Core::Armgba => {
            put("arq_gba_link_mode", "off");
            put(
                "arq_gba_bios",
                if bios { "nintendo" } else { "open-source" },
            );
            put(
                "arq_gba_skip_bios",
                if bios { "disabled" } else { "enabled" },
            );
            // L + R + START held is no restart here
            put("arq_gba_restart_buttons", "off");
        }
        Core::Snes9x => put("snes9x_overscan", "enabled"),
        Core::Supafaust => {
            put("supafaust_thread_affinity_emu", "0x0");
            put("supafaust_thread_affinity_ppu", "0x0");
        }
        Core::PcsxRearmed => {
            put("pcsx_rearmed_frameskip_type", "auto");
            put("pcsx_rearmed_bios", "auto");
            put("pcsx_rearmed_memcard1", "libretro");
            put("pcsx_rearmed_memcard2", "none");
            // the sound is taken on the thread that runs the core, so the SPU stays on it
            put("pcsx_rearmed_spu_thread", "disabled");
        }
        Core::Gambatte => {
            put("gambatte_gb_colorization", "internal");
            put("gambatte_gb_internal_palette", "Special 4 (TI-83 Legacy)");
        }
        Core::Picodrive => put("picodrive_frameskip", "auto"),
        Core::GenesisPlusGx => put("genesis_plus_gx_frameskip", "auto"),
        Core::Fceumm | Core::Nestopia | Core::Dsperate | Core::Pico8 | Core::PortMaster => {}
    }
    if let Some((key, value)) = colour_option(which, colour) {
        put(key, value);
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn mgba_has_no_game_boy_player() {
        let options = core_options(Core::Mgba, "auto", false, true);
        assert!(options.contains(&("mgba_force_gbp", "OFF".to_string())));
    }

    #[test]
    fn a_game_boy_game_is_an_original_game_boy_in_the_ti_83_palette_and_nothing_else_is() {
        for canvas in [Canvas::WIDE, Canvas::SQUARE] {
            let options = game_boy_options(Core::Mgba, true, canvas);
            assert!(options.contains(&("mgba_gb_model", "Game Boy")));
            assert!(options.contains(&("mgba_gb_colors_preset", "0")));
            assert!(options.contains(&("mgba_gb_colors", "TI-83 Legacy")));
            assert!(game_boy_options(Core::Gambatte, true, canvas).is_empty());
        }
        for canvas in Canvas::ALL {
            assert!(game_boy_options(Core::Mgba, false, canvas).is_empty());
            for core in [Core::Gpsp, Core::Snes9x, Core::PcsxRearmed] {
                assert!(game_boy_options(core, true, canvas).is_empty(), "{core:?}");
            }
        }
    }

    #[test]
    fn on_a_640x480_screen_a_game_boy_game_is_in_silver_shiro_on_either_core() {
        let mgba = game_boy_options(Core::Mgba, true, Canvas::FOUR_THREE);
        assert!(mgba.contains(&("mgba_gb_model", "Game Boy")));
        assert!(mgba.contains(&("mgba_gb_colors", "Silver Shiro")));
        let gambatte = game_boy_options(Core::Gambatte, true, Canvas::FOUR_THREE);
        assert!(gambatte.contains(&("gambatte_gb_internal_palette", "TWB64 - Pack 2")));
        assert!(gambatte.contains(&("gambatte_gb_palette_twb64_2", "TWB64 117 - Silver Shiro")));
        // the patch gives mGBA the palette by the name asked for
        let patch = include_str!("../../../cores/mgba/ti83-legacy-palette.patch");
        assert!(patch.contains("{ \"Silver Shiro\", UNIFORM_PAL("));
    }

    #[test]
    fn each_core_spells_colour_correction_its_own_way() {
        assert_eq!(
            colour_option(Core::Mgba, true),
            Some(("mgba_color_correction", "Auto"))
        );
        assert_eq!(
            colour_option(Core::Mgba, false),
            Some(("mgba_color_correction", "OFF"))
        );
        assert_eq!(
            colour_option(Core::Gpsp, true),
            Some(("gpsp_color_correction", "enabled"))
        );
        assert_eq!(
            colour_option(Core::Gpsp, false),
            Some(("gpsp_color_correction", "disabled"))
        );
        assert_eq!(
            colour_option(Core::Armgba, true),
            Some(("arq_gba_color_correction", "enabled"))
        );
    }

    #[test]
    fn armgba_has_its_link_off_whatever_the_serial_mode() {
        for serial in ["auto", "cable", "wireless"] {
            let set = core_options(Core::Armgba, serial, false, true);
            assert!(
                set.contains(&("arq_gba_link_mode", "off".into())),
                "{set:?}"
            );
            assert!(
                !set.iter().any(|(k, _)| *k == "arq_gba_link_port"),
                "{set:?}"
            );
        }
    }

    fn keys(which: Core) -> Vec<&'static str> {
        core_options(which, "auto", true, true)
            .into_iter()
            .map(|(k, _)| k)
            .collect()
    }

    #[test]
    fn every_option_is_spelt_with_its_own_core_s_prefix() {
        for which in Core::ALL {
            // armGBA, renamed arqGBA, spells its options arq_gba_ under its old name here
            let prefix = match which {
                Core::Armgba => "arq_gba_".to_string(),
                _ => format!("{}_", which.as_str()),
            };
            for key in keys(which) {
                assert!(key.starts_with(&prefix), "{key} set on {which:?}");
            }
        }
    }

    #[test]
    fn frame_skipping_is_asked_for_by_each_core_s_own_name_for_it() {
        let skip = |which| {
            core_options(which, "auto", false, false)
                .into_iter()
                .find(|(k, _)| k.contains("frameskip"))
        };
        assert_eq!(skip(Core::Mgba), Some(("mgba_frameskip", "auto".into())));
        assert_eq!(skip(Core::Gpsp), Some(("gpsp_frameskip", "auto".into())));
        assert_eq!(
            skip(Core::PcsxRearmed),
            Some(("pcsx_rearmed_frameskip_type", "auto".into())),
            "pcsx_rearmed's _frameskip is an interval, not a mode"
        );
        assert_eq!(skip(Core::Snes9x), None, "Snes9x has no frame skipping");
        assert_eq!(
            skip(Core::Supafaust),
            None,
            "Supafaust has no frame skipping"
        );
    }

    #[test]
    fn the_consoles_take_no_handheld_options() {
        for which in [Core::Snes9x, Core::Supafaust, Core::PcsxRearmed] {
            assert_eq!(
                core_options(which, "rfu", true, true),
                core_options(which, "auto", false, false),
                "{which:?} took a serial mode, a BIOS boot or colour correction"
            );
        }
        assert!(core_options(Core::PcsxRearmed, "auto", false, false)
            .contains(&("pcsx_rearmed_memcard1", "libretro".into())));
    }

    #[test]
    fn pcsx_rearmed_keeps_its_spu_on_the_core_s_thread() {
        assert!(core_options(Core::PcsxRearmed, "auto", false, false)
            .contains(&("pcsx_rearmed_spu_thread", "disabled".into())));
    }

    #[test]
    fn a_missing_console_core_is_stood_in_for_at_its_system_s_size() {
        assert_eq!(stand_in(Core::Mgba).video_size(), (240, 160));
        assert_eq!(stand_in(Core::Snes9x).video_size(), (256, 224));
        assert_eq!(stand_in(Core::Supafaust).video_size(), (256, 224));
        assert_eq!(stand_in(Core::PcsxRearmed).video_size(), (320, 240));
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn candidates_search_the_named_cores_own_filename_only() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);

        let root = Path::new("/root");
        let mgba = candidates(root, Core::Mgba);
        let gpsp = candidates(root, Core::Gpsp);
        assert_ne!(mgba, gpsp, "the two cores searched the same paths");
        assert!(!mgba.is_empty());
        assert!(!gpsp.is_empty());
        for path in &mgba {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("mgba_libretro"), "{name} is not mGBA's");
        }
        for path in &gpsp {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with("gpsp_libretro"), "{name} is not gpSP's");
        }
    }

    #[test]
    fn candidates_search_the_roots_own_system_directory() {
        let _g = lock();
        std::env::remove_var(CORE_ENV);
        let root = Path::new("/some/content/root");
        assert_eq!(
            candidates(root, Core::Gpsp)[0],
            root.join("System").join(dylib_name(Core::Gpsp)),
        );
    }

    #[test]
    fn the_env_override_ignores_which_core_was_asked_for() {
        let _g = lock();
        std::env::set_var(CORE_ENV, "/dev/null/named-core");
        let root = Path::new("/root");
        let mgba = candidates(root, Core::Mgba);
        let gpsp = candidates(root, Core::Gpsp);
        std::env::remove_var(CORE_ENV);
        assert_eq!(mgba, vec![PathBuf::from("/dev/null/named-core")]);
        assert_eq!(
            mgba, gpsp,
            "the override stopped winning for one of the cores"
        );
    }
}
