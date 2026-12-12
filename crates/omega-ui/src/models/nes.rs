//! The NES cart and the Famicom's, a NES game's two shells: the grey American and European cart
//! for a game whose file name says it is from the USA or Europe, the Famicom's for any other,
//! one from Japan or one whose region the name does not say. `Config/cart_shell.ini` can force
//! either (`nes` or `fc`). Both are drawn as pixel art of the project's own (assets/nes_cart.png
//! and famicom_cart.png, see [`super::picture`]): the NES cart with its ribbed grip down the
//! left, its label well open at the top on the right and the arrow under it; the Famicom's with
//! its label wide across a raised front and the connector's housing at its foot.
//!
//! The NES cart is 120 by 133 mm, drawn to stand as tall as the DS card on the shelf; the
//! Famicom's about 106 by 68 mm, at the size of the Mega Drive cart.

use omega_store::{Cart, Outline, Platform, Region};

use super::picture::Picture;
use crate::cart::{Board, CartFace, Spec};

#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub enum NesShell {
    /// The grey cart of the NES, America's and Europe's.
    Nes,
    /// The Famicom's.
    Famicom,
}

/// How thick each stands, as a share of its width: about 17 mm on 120, and 15 on 106.
pub const NES_THICK: f32 = 17.0 / 120.0;
pub const FC_THICK: f32 = 15.0 / 106.0;

/// How big they stand on the shelf: at their own size, each of the picture's pixels two of the
/// screen's.
pub const SHELF_SCALE: f32 = 1.0;

/// The outlines, in the pictures' pixels. Where the foot steps in, the step sits half a pixel
/// up and the foot's right edge half a pixel in, so each side takes its colour from the
/// plastic's last pixel, not from the clear beside the foot.
const NES_OUTLINE: &[(f32, f32)] = &[
    (1.0, 0.0),
    (123.0, 0.0),
    (124.0, 1.0),
    (124.0, 111.5),
    (115.5, 111.5),
    (115.5, 138.0),
    (8.0, 138.0),
    (8.0, 111.5),
    (0.0, 111.5),
    (0.0, 1.0),
];

const FC_OUTLINE: &[(f32, f32)] = &[
    (1.0, 0.0),
    (147.0, 0.0),
    (148.0, 1.0),
    (148.0, 76.5),
    (147.0, 77.5),
    (136.5, 77.5),
    (136.5, 93.0),
    (10.0, 93.0),
    (10.0, 77.5),
    (1.0, 77.5),
    (0.0, 76.5),
    (0.0, 1.0),
];

static NES: Picture = Picture::new(
    include_bytes!("../../assets/nes_cart.png"),
    (124, 138),
    // open at the top, the label wrapping over it
    (51, 0, 56, 94),
    NES_OUTLINE,
    Board {
        x: (0.1, 0.9),
        top: 0.3,
        pins: (0.15, 0.85),
        contacts_from: 0.9,
        traces_from: 0.8,
    },
);

static FAMICOM: Picture = Picture::new(
    include_bytes!("../../assets/famicom_cart.png"),
    (148, 93),
    (12, 12, 124, 60),
    FC_OUTLINE,
    Board {
        x: (0.1, 0.9),
        top: 0.2,
        pins: (0.12, 0.88),
        contacts_from: 0.88,
        traces_from: 0.78,
    },
);

fn picture(shell: NesShell) -> &'static Picture {
    match shell {
        NesShell::Nes => &NES,
        NesShell::Famicom => &FAMICOM,
    }
}

/// Whether a game named `stem` stands in the NES cart: only when its name says the USA or
/// Europe.
pub fn nes_shaped(stem: &str) -> bool {
    matches!(Region::from_tags(stem), Some(Region::Usa | Region::Europe))
}

/// The shell `cart` stands in: the one its cart_shell.ini line forces, else by its name.
pub fn shell_of(cart: &Cart) -> NesShell {
    match cart.shell.map(|c| c.outline) {
        Some(Outline::Nes) => NesShell::Nes,
        Some(Outline::Fc) => NesShell::Famicom,
        _ if cart.platform == Platform::Nes && nes_shaped(&cart.stem) => NesShell::Nes,
        _ => NesShell::Famicom,
    }
}

pub(crate) fn outline(shell: NesShell) -> (Vec<(f32, f32)>, (f32, f32)) {
    picture(shell).outline()
}

pub(crate) fn spec(shell: NesShell) -> Spec {
    picture(shell).spec()
}

pub(crate) fn face(shell: NesShell, label: &[u8]) -> CartFace {
    picture(shell).face(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::picture::checks::sound;

    #[test]
    fn both_pictures_are_sound() {
        sound(&NES);
        sound(&FAMICOM);
    }

    #[test]
    fn the_nes_cart_is_as_tall_as_the_ds_card_and_the_famicom_as_the_mega_drive() {
        assert_eq!(NES.face_box(), (248, 276));
        assert_eq!(FAMICOM.face_box().0, 296);
    }

    #[test]
    fn only_a_game_from_the_usa_or_europe_wears_the_nes_cart() {
        assert!(nes_shaped("Super Mario Bros. (USA)"));
        assert!(nes_shaped("Zelda (Europe) (Rev 1)"));
        assert!(!nes_shaped("Rockman (Japan)"));
        assert!(!nes_shaped("Contra"));
    }
}
