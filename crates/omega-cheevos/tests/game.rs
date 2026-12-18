use std::path::Path;

use omega_cheevos::game::{console_for, hash, hash_file, identify, GB, GBA, GBC, MEGA_DRIVE, NES, PS1, SNES};
use omega_store::Platform;

fn gb_rom(cgb: u8) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x143] = cgb;
    rom
}

#[test]
fn each_system_counts_as_its_retroachievements_console() {
    assert_eq!(console_for(Platform::Gba, &[]), Some(GBA));
    assert_eq!(console_for(Platform::Snes, &[]), Some(SNES));
    assert_eq!(console_for(Platform::Ps1, &[]), Some(PS1));
    assert_eq!(console_for(Platform::Nes, &[]), Some(NES));
    assert_eq!(console_for(Platform::Md, &[]), Some(MEGA_DRIVE));
    assert_eq!(console_for(Platform::Pico8, &[]), None);
}

#[test]
fn a_nes_dump_hashes_the_same_with_its_ines_header_or_without() {
    let rom: Vec<u8> = (0..0x8000u32).map(|i| (i * 7) as u8).collect();
    let mut headed = b"NES\x1a\x02\x01".to_vec();
    headed.resize(16, 0);
    headed.extend_from_slice(&rom);
    assert!(hash(NES, &rom).is_some());
    assert_eq!(hash(NES, &headed), hash(NES, &rom));
}

#[test]
fn the_ds_keeps_its_own_achievements() {
    assert_eq!(console_for(Platform::Nds, &[]), None);
    assert_eq!(identify(Platform::Nds, Path::new("x.nds")), None);
}

#[test]
fn the_cgb_flag_picks_game_boy_color_on_either_shelf() {
    for p in [Platform::Gb, Platform::Gbc] {
        assert_eq!(console_for(p, &gb_rom(0x00)), Some(GB));
        assert_eq!(console_for(p, &gb_rom(0x80)), Some(GBC));
        assert_eq!(console_for(p, &gb_rom(0xc0)), Some(GBC));
        assert_eq!(console_for(p, &[]), Some(GB));
    }
}

#[test]
fn hashes_the_whole_rom_with_md5() {
    let rom: Vec<u8> = (0..0x8000u32).map(|i| (i * 7 + 3) as u8).collect();
    for console in [GBA, GB, GBC] {
        assert_eq!(
            hash(console, &rom).as_deref(),
            Some("3db4f65017c15021ae233458aa7e0702")
        );
    }
}

#[test]
fn a_snes_dump_hashes_the_same_with_its_copier_header() {
    let rom: Vec<u8> = (0..0x8000u32).map(|i| (i * 13 + 1) as u8).collect();
    let mut headed = vec![0u8; 512];
    headed.extend_from_slice(&rom);
    assert_eq!(hash(SNES, &rom), hash(SNES, &headed));
}

#[test]
fn a_cart_is_identified_from_its_file() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("x.gbc");
    std::fs::write(&path, gb_rom(0x80)).unwrap();
    let (console, h) = identify(Platform::Gbc, &path).unwrap();
    assert_eq!(console, GBC);
    assert_eq!(Some(h), hash(GBC, &gb_rom(0x80)));
    assert_eq!(identify(Platform::Gba, &d.path().join("gone.gba")), None);
}

#[test]
fn a_disc_that_is_not_there_has_no_hash() {
    assert_eq!(
        identify(Platform::Ps1, Path::new("/nowhere/game.cue")),
        None
    );
}

/// RetroAchievements' number for the Sega CD, whose hash is the first 512 bytes of the first
/// sector's data: a disc small enough to make in a test, read through the same reader as a
/// PlayStation disc.
const SEGA_CD: u32 = 9;

/// The disc tests/data/segacd.chd was made from (chdman createcd): 64 MODE1/2352 sectors, the
/// first one's data opening as a Sega CD's.
fn segacd_bin() -> Vec<u8> {
    let bcd = |n: usize| ((n / 10) << 4 | (n % 10)) as u8;
    let mut out = Vec::new();
    for i in 0..64usize {
        let lba = i + 150;
        out.push(0);
        out.extend([0xFF; 10]);
        out.push(0);
        out.extend([bcd(lba / 4500), bcd((lba / 75) % 60), bcd(lba % 75), 1]);
        let mut data: Vec<u8> = (0..2048).map(|j| ((i * 7 + j) & 0xFF) as u8).collect();
        if i == 0 {
            data[..16].copy_from_slice(b"SEGADISCSYSTEM  ");
        }
        out.extend(data);
        out.extend([0u8; 288]);
    }
    out
}

#[test]
fn a_disc_kept_as_chd_hashes_as_its_cue_and_bin_do() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("segacd.bin"), segacd_bin()).unwrap();
    let cue = d.path().join("segacd.cue");
    std::fs::write(
        &cue,
        "FILE \"segacd.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
    )
    .unwrap();
    let chd = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/segacd.chd");
    let from_cue = hash_file(SEGA_CD, &cue).expect("the .cue gave no hash");
    // the md5 of the first sector's first 512 bytes of data, past its sync and header
    assert_eq!(from_cue, "06b497493eb256b7c285a53010590795");
    assert_eq!(
        hash_file(SEGA_CD, &chd).as_deref(),
        Some(from_cue.as_str()),
        "the .chd hashed otherwise than its .cue and .bin"
    );
}

#[test]
fn a_chd_listed_in_an_m3u_is_hashed() {
    let d = tempfile::tempdir().unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/segacd.chd"),
        d.path().join("Game (Disc 1).chd"),
    )
    .unwrap();
    let m3u = d.path().join("Game.m3u");
    std::fs::write(&m3u, "Game (Disc 1).chd\r\n").unwrap();
    assert_eq!(
        hash_file(SEGA_CD, &m3u).as_deref(),
        Some("06b497493eb256b7c285a53010590795")
    );
}

#[test]
fn a_file_that_is_no_chd_gives_no_hash() {
    let d = tempfile::tempdir().unwrap();
    let chd = d.path().join("broken.chd");
    std::fs::write(&chd, b"not a chd at all").unwrap();
    assert_eq!(hash_file(SEGA_CD, &chd), None);
}

/// A real PlayStation disc as CHD against the same disc as .cue and .bin (chdman extractcd):
/// OMEGA_PS1_CHD and OMEGA_PS1_CUE name them.
#[test]
#[ignore]
fn a_playstation_disc_as_chd_hashes_as_its_cue_does() {
    let chd = std::env::var("OMEGA_PS1_CHD").expect("OMEGA_PS1_CHD");
    let cue = std::env::var("OMEGA_PS1_CUE").expect("OMEGA_PS1_CUE");
    let from_cue = hash_file(PS1, Path::new(&cue)).expect("the .cue gave no hash");
    let from_chd = hash_file(PS1, Path::new(&chd)).expect("the .chd gave no hash");
    eprintln!("cue {from_cue} chd {from_chd}");
    assert_eq!(from_chd, from_cue);
}
