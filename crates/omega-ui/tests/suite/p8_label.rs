//! A PICO-8 cart's face: its label, pixel art, the whole face, none of it cropped, scaled to the
//! nearest pixel and kept sharp, cut afresh into a folder of its own, and never shrunk; a game with no label the cart whole, its
//! title in the window only.

use std::path::Path;

use omega_store::{scan, Platform};
use omega_ui::{cart_face, cut_label, keep_size};
use tempfile::TempDir;

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];

fn card() -> TempDir {
    let d = tempfile::tempdir().expect("tempdir");
    for sub in ["Games/PICO8", "Labels/PICO8"] {
        std::fs::create_dir_all(d.path().join(sub)).expect("create content dir");
    }
    d
}

fn write_png(path: &Path, w: u32, h: u32, px: impl Fn(u32, u32) -> [u8; 4]) {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&px(x, y));
        }
    }
    let f = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png header")
        .write_image_data(&rgba)
        .expect("png data");
}

#[test]
fn a_pico8_label_is_scaled_to_the_nearest_pixel_with_nothing_between_its_colours() {
    let d = card();
    std::fs::write(d.path().join("Games/PICO8/Sharp.p8"), b"pico-8 cartridge").unwrap();
    // a checkerboard of single pixels, the hardest picture to keep sharp
    write_png(
        &d.path().join("Labels/PICO8/Sharp.png"),
        128,
        128,
        |x, y| {
            if (x + y) % 2 == 0 {
                [0, 0, 0, 255]
            } else {
                [255, 255, 255, 255]
            }
        },
    );
    let carts = scan(d.path()).unwrap();
    let cart = carts
        .iter()
        .find(|c| c.platform == Platform::Pico8)
        .expect("the cart");
    assert!(cut_label(cart));
    assert!(d
        .path()
        .join("Labels/PICO8/.cut-whole-sharp/Sharp.png")
        .is_file());
    assert!(!d.path().join("Labels/PICO8/.cut/Sharp.png").exists());

    let blended = cart_face(cart)
        .rgba
        .chunks_exact(4)
        .filter(|px| px[3] == 255)
        .filter(|px| px[..3] != BLACK && px[..3] != WHITE)
        .count();
    assert_eq!(blended, 0, "pixels blended between the label's colours");
}

#[test]
fn a_label_the_carts_own_size_is_the_whole_face_each_pixel_a_two_by_two_block() {
    let d = card();
    std::fs::write(
        d.path().join("Games/PICO8/Whole.p8.png"),
        b"pico-8 cartridge",
    )
    .unwrap();
    // each pixel its own colour, so any pixel cropped, moved or blended shows
    let px = |x: u32, y: u32| [x as u8, y as u8, (x * 7 + y * 3) as u8, 255];
    write_png(&d.path().join("Labels/PICO8/Whole.p8.png"), 160, 205, px);
    let carts = scan(d.path()).unwrap();
    let cart = carts
        .iter()
        .find(|c| c.platform == Platform::Pico8)
        .expect("the cart");
    let face = cart_face(cart);
    assert_eq!((face.w, face.h), (320, 410));
    let mut wrong = 0;
    for y in 0..face.h {
        for x in 0..face.w {
            let got = &face.rgba[((y * face.w + x) * 4) as usize..][..4];
            // the cart's cut corners are clear; the rest is the label's pixel under it
            if got[3] == 255 && got[..3] != px(x / 2, y / 2)[..3] {
                wrong += 1;
            }
        }
    }
    assert_eq!(wrong, 0, "pixels not the label's own at twice its size");
    // its edges are there: nothing of it cut off
    let at = |x: u32, y: u32| face.rgba[((y * face.w + x) * 4) as usize + 3];
    assert_eq!(at(160, 0), 255);
    assert_eq!(at(160, 409), 255);
    assert_eq!(at(0, 205), 255);
    assert_eq!(at(319, 205), 255);
}

#[test]
fn a_pico8_label_is_never_shrunk() {
    assert_eq!(keep_size(Platform::Pico8, 1024, 1024), None);
    assert_eq!(keep_size(Platform::Pico8, 128, 128), None);
}

#[test]
fn a_pico8_game_with_no_label_is_its_cart_with_the_title_in_the_window() {
    let d = card();
    std::fs::write(d.path().join("Games/PICO8/Plain.p8"), b"pico-8 cartridge").unwrap();
    let carts = scan(d.path()).unwrap();
    let cart = carts
        .iter()
        .find(|c| c.platform == Platform::Pico8)
        .expect("the cart");
    let face = cart_face(cart);
    let at = |x: u32, y: u32| -> [u8; 4] {
        face.rgba[((y * face.w + x) * 4) as usize..][..4]
            .try_into()
            .unwrap()
    };
    // the window holds the title on its colour; beside it is the cart's grey plastic and at its
    // foot the cart's dark band, neither of them the title's colour
    let title = at(face.w / 2, 48 + 20);
    assert_eq!(title[3], 255);
    let plastic = at(8, face.h / 2);
    let band = at(face.w / 2, 180 * 2);
    assert_eq!((plastic[3], band[3]), (255, 255));
    assert_ne!(plastic[..3], title[..3], "the title covers the plastic");
    assert_ne!(band[..3], title[..3], "the title covers the band");
    let grey = |p: [u8; 4]| p[0].abs_diff(p[1]) < 24 && p[1].abs_diff(p[2]) < 24;
    assert!(
        grey(plastic),
        "the plastic is not the cart's grey: {plastic:?}"
    );
    assert!(
        band[..3].iter().all(|&c| c < 100),
        "the band is not dark: {band:?}"
    );
    // the corners are still cut
    assert_eq!(at(0, 0)[3], 0);
}
