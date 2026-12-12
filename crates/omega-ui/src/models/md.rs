//! The Mega Drive cart, as the Genesis's: pixel art of the project's own (assets/md_cart.png,
//! see [`super::picture`]), its black plastic with the rolled sides lit down their middle, the
//! slot cut in its left side, and the recess its label sits in, open at the top of the cart. The
//! label is drawn whole, to the recess's shape: none of its title or foot is cut off.
//!
//! The cart is 107 by 70 mm and 15 mm thick.

use super::picture::Picture;
use crate::cart::{Board, CartFace, Spec};

/// How thick the cart is, as a share of its width: 15 mm on its 107.
pub const THICK: f32 = 15.0 / 107.0;

/// How big the cart stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// The picture's size, in its own pixels.
const ART: (u32, u32) = (148, 95);

/// The outline, in the picture's pixels: its round corners.
const OUTLINE: &[(f32, f32)] = &[
    (2.0, 0.0),
    (146.0, 0.0),
    (147.0, 1.0),
    (148.0, 2.0),
    (148.0, 92.0),
    (147.0, 93.0),
    (146.0, 95.0),
    (2.0, 95.0),
    (1.0, 93.0),
    (0.0, 92.0),
    (0.0, 2.0),
    (1.0, 1.0),
];

static MD: Picture = Picture::new(
    include_bytes!("../../assets/md_cart.png"),
    ART,
    (26, 0, 97, 87),
    OUTLINE,
    Board {
        x: (0.2, 0.8),
        top: 0.25,
        pins: (0.22, 0.78),
        contacts_from: 0.88,
        traces_from: 0.78,
    },
);

pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    MD.outline()
}

pub(crate) fn spec() -> Spec {
    MD.spec()
}

pub(crate) fn face(label: &[u8]) -> CartFace {
    MD.face(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_sound() {
        crate::models::picture::checks::sound(&MD);
    }

    #[test]
    fn the_recess_takes_the_middle_of_the_cart_from_its_top() {
        let (lx, ly, lw, lh) = MD.label_rect();
        assert!(
            lx > MD.face_box().0 / 6 && lx + lw <= MD.face_box().0 * 5 / 6,
            "{lx} {lw}"
        );
        assert!(ly == 0 && ly + lh > MD.face_box().1 * 8 / 10, "{ly} {lh}");
        assert_eq!((MD.face_box().0, MD.face_box().1), (296, 190));
    }
}
