//! A port's "cart": the Retroid Pocket 6, pixel art of the project's own (assets/pocket.png,
//! see [`super::picture`]) drawn after a straight-on picture of one: the warm grey shell, the
//! screen in its dark bezel, clear for the port's art, the sticks with their lit rings, the
//! d-pad, and the four face buttons in their colours with their letters. The port's art fills
//! the screen and the handheld round it stays the picture's own.
//!
//! It stands at the same scale as the carts, so a handheld is about twice as wide as a cart.

use super::picture::Picture;
use crate::cart::{Board, CartFace, Spec};

/// How thick it is, as a share of its width.
pub const THICK: f32 = 0.08;

/// How big it stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// The picture's size, in its own pixels.
const ART: (u32, u32) = (274, 110);

/// The outline, in the picture's pixels, clockwise from the top left.
const OUTLINE: &[(f32, f32)] = &[
    (37.0, 0.0),
    (239.0, 0.0),
    (249.0, 2.0),
    (253.0, 4.0),
    (257.0, 6.0),
    (260.0, 8.0),
    (265.0, 12.0),
    (268.0, 16.0),
    (268.0, 20.0),
    (270.0, 28.0),
    (272.0, 36.0),
    (273.0, 44.0),
    (274.0, 52.0),
    (274.0, 60.0),
    (273.0, 68.0),
    (272.0, 76.0),
    (270.0, 84.0),
    (266.0, 92.0),
    (263.0, 96.0),
    (260.0, 100.0),
    (254.0, 104.0),
    (250.0, 106.0),
    (243.0, 108.0),
    (235.0, 110.0),
    (36.0, 110.0),
    (30.0, 108.0),
    (24.0, 106.0),
    (20.0, 104.0),
    (14.0, 100.0),
    (10.0, 96.0),
    (8.0, 92.0),
    (4.0, 84.0),
    (2.0, 76.0),
    (1.0, 68.0),
    (0.0, 60.0),
    (0.0, 52.0),
    (1.0, 44.0),
    (2.0, 36.0),
    (4.0, 28.0),
    (6.0, 20.0),
    (7.0, 16.0),
    (10.0, 12.0),
    (15.0, 8.0),
    (17.0, 6.0),
    (21.0, 4.0),
    (27.0, 2.0),
];

static POCKET: Picture = Picture::new(
    include_bytes!("../../assets/pocket.png"),
    ART,
    // the screen
    (56, 11, 163, 93),
    OUTLINE,
    Board {
        x: (0.25, 0.75),
        top: 0.2,
        pins: (0.3, 0.7),
        contacts_from: 0.9,
        traces_from: 0.8,
    },
);

pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    POCKET.outline()
}

pub(crate) fn spec() -> Spec {
    POCKET.spec()
}

pub(crate) fn face(label: &[u8]) -> CartFace {
    POCKET.face(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_sound() {
        crate::models::picture::checks::sound(&POCKET);
        assert_eq!((POCKET.face_box().0, POCKET.face_box().1), (548, 220));
    }

    #[test]
    fn the_screen_takes_the_middle() {
        let (lx, _, lw, _) = POCKET.label_rect();
        assert!(lx > POCKET.face_box().0 / 6 && lx + lw < POCKET.face_box().0 * 5 / 6);
    }
}
