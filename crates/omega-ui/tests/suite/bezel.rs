use omega_store::Platform;
use omega_ui::{bezel_mark_face, mark_height, mark_rect, rim, BEZEL_INK, RIM_W};

#[test]
fn the_mark_is_printed_at_a_size_the_band_can_carry() {
    assert_eq!(
        mark_height(48.0),
        30,
        "the band a 640x480 panel leaves inside the rim"
    );
    assert_eq!(
        mark_height(150.0),
        36,
        "a deep band prints no larger than 36"
    );
    assert_eq!(
        mark_height(20.0),
        16,
        "a thin band prints no smaller than 16"
    );
}

#[test]
fn every_system_has_its_mark_at_the_height_asked_for() {
    for platform in [Platform::Gba, Platform::Gb, Platform::Gbc] {
        let face = bezel_mark_face(platform, 20).expect("no mark");
        assert_eq!(face.h, 20, "{platform:?}");
        assert!(
            (150..400).contains(&face.w),
            "{platform:?}: a {}x20 mark is not a wordmark's shape",
            face.w
        );
        assert_eq!(face.rgba.len(), (face.w * face.h * 4) as usize);
        let inked = face.rgba.chunks_exact(4).filter(|p| p[3] > 128).count();
        assert!(
            inked > (face.w * face.h) as usize / 8,
            "{platform:?}: only {inked} pixels of ink"
        );
    }
    for platform in [Platform::Gb, Platform::Gbc] {
        let face = bezel_mark_face(platform, 20).expect("no mark");
        assert!(
            face.rgba.chunks_exact(4).all(|p| p[..3] == BEZEL_INK),
            "{platform:?}: the mark is not printed in the bezel ink"
        );
    }
}

#[test]
fn the_gba_mark_is_white_edged_in_black() {
    let face = bezel_mark_face(Platform::Gba, 30).expect("no mark");
    let solid = |p: &&[u8]| p[3] == 255;
    let white = face
        .rgba
        .chunks_exact(4)
        .filter(solid)
        .filter(|p| p[0] > 240)
        .count();
    let black = face
        .rgba
        .chunks_exact(4)
        .filter(solid)
        .filter(|p| p[0] < 16)
        .count();
    assert!(white > 400, "only {white} white pixels");
    assert!(black > 400, "only {black} black pixels round the white");
    let (x, y) = (0, face.h as usize / 2);
    let edge = &face.rgba[(y * face.w as usize + x) * 4..][..4];
    assert!(
        edge[3] == 0 || edge[0] < 64,
        "the mark's left side is not edged: {edge:?}"
    );
}

#[test]
fn the_gba_mark_reads_game_boy_advance_and_no_more() {
    // GAME BOY ADVANCE alone is under 9 times as wide as it is tall; with the SP logo's "SP"
    // it would be over 10.
    let face = bezel_mark_face(Platform::Gba, 30).expect("no mark");
    let aspect = face.w as f32 / face.h as f32;
    assert!((8.0..9.0).contains(&aspect), "a {}x{} mark", face.w, face.h);
}

#[test]
fn a_band_under_the_picture_carries_the_screens_rim_along_its_top() {
    let picture = [0.0, 0.0, 640.0, 427.0];
    let (rest, rim_at) = rim([0.0, 427.0, 640.0, 53.0], picture);
    assert_eq!(rim_at, Some([0.0, 427.0, 640.0, RIM_W]));
    assert_eq!(rest, [0.0, 427.0 + RIM_W, 640.0, 53.0 - RIM_W]);
}

#[test]
fn a_rim_reaches_round_the_corners_of_a_narrower_picture_and_no_further() {
    let picture = [80.0, 24.0, 480.0, 432.0];
    let (_, above) = rim([0.0, 0.0, 640.0, 24.0], picture);
    assert_eq!(
        above,
        Some([80.0 - RIM_W, 24.0 - RIM_W, 480.0 + 2.0 * RIM_W, RIM_W])
    );
    let (rest, left) = rim([0.0, 24.0, 80.0, 432.0], picture);
    assert_eq!(left, Some([80.0 - RIM_W, 24.0, RIM_W, 432.0]));
    assert_eq!(rest, [0.0, 24.0, 80.0 - RIM_W, 432.0]);
    let (rest, right) = rim([560.0, 24.0, 80.0, 432.0], picture);
    assert_eq!(right, Some([560.0, 24.0, RIM_W, 432.0]));
    assert_eq!(rest, [560.0 + RIM_W, 24.0, 80.0 - RIM_W, 432.0]);
}

#[test]
fn a_band_that_meets_the_picture_nowhere_has_no_rim() {
    let band = [0.0, 0.0, 720.0, 90.0];
    assert_eq!(rim(band, [0.0, 200.0, 720.0, 480.0]), (band, None));
}

#[test]
fn a_mark_shrunk_small_keeps_its_strokes_rather_than_dropping_them() {
    let big = bezel_mark_face(Platform::Gba, 40).expect("no mark");
    let small = bezel_mark_face(Platform::Gba, 16).expect("no mark");
    let ink = |f: &omega_ui::UndoFace| {
        f.rgba.chunks_exact(4).map(|p| p[3] as f32).sum::<f32>() / (f.w * f.h) as f32
    };
    assert!(
        (ink(&big) - ink(&small)).abs() < ink(&big) * 0.15,
        "the mark's ink went from {} to {} a pixel",
        ink(&big),
        ink(&small)
    );
}

#[test]
fn the_mark_is_centred_across_its_band_and_inside_it() {
    let narrow = [0.0, 427.0, 640.0, 53.0];
    let r = mark_rect(narrow, 262, 20);
    assert_eq!(r[0], 189.0);
    assert!(r[1] >= 427.0 && r[1] + r[3] <= 480.0, "{r:?}");
    assert_eq!(
        r[1], 444.0,
        "a narrow band carries the mark across its middle"
    );

    let deep = [0.0, 570.0, 720.0, 150.0];
    let r = mark_rect(deep, 420, 32);
    assert_eq!(r[0], 150.0);
    assert!(r[1] > 570.0 && r[1] + r[3] < 720.0 - 32.0, "{r:?}");
}
