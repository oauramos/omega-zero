//! The DS game card: pixel art of the project's own (assets/nds_cart.png, see
//! [`super::picture`]), drawn to the shapes of a flat line drawing of the card: the grey
//! plastic with its dark rim, the sticker's recess with its corner cut bottom left, and the
//! arrow under it. The whole sticker shows through the recess: a label scan is the sticker as
//! printed, NINTENDO DS band and foot strip included, so the card draws none of its own.
//!
//! The real card is 35 by 33 mm and 3.8 mm thick. Its corner bottom left is cut away on a wide
//! curve, as the card's is so it goes into the slot one way only.

use super::picture::Picture;
use crate::cart::{Board, CartFace, Spec};

/// How thick the card is, as a share of its width: 3.8 mm on its 35.
pub const THICK: f32 = 3.8 / 35.0;

/// How big the card stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// The picture's size, in its own pixels.
const ART: (u32, u32) = (126, 133);

/// The well the label shows through, in the picture's pixels: the sticker's whole recess.
const WELL: (u32, u32, u32, u32) = (12, 9, 102, 108);

/// The card's outline, in the picture's pixels: its round corners, and the corner cut away
/// bottom left on its wide curve.
const OUTLINE: &[(f32, f32)] = &[
    (4.0, 0.0),
    (122.0, 0.0),
    (124.0, 1.0),
    (125.0, 2.0),
    (126.0, 4.0),
    (126.0, 130.0),
    (125.0, 131.0),
    (124.0, 132.0),
    (123.0, 133.0),
    (18.0, 133.0),
    (15.0, 132.0),
    (13.0, 131.0),
    (11.0, 130.0),
    (9.0, 128.0),
    (7.0, 126.0),
    (5.0, 124.0),
    (4.0, 122.0),
    (3.0, 121.0),
    (2.0, 120.0),
    (1.0, 117.0),
    (0.0, 114.0),
    (0.0, 4.0),
    (1.0, 2.0),
    (2.0, 1.0),
];

static NDS: Picture = Picture::new(
    include_bytes!("../../assets/nds_cart.png"),
    ART,
    WELL,
    OUTLINE,
    Board {
        x: (0.12, 0.88),
        top: 0.2,
        pins: (0.15, 0.85),
        contacts_from: 0.9,
        traces_from: 0.8,
    },
);

pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    NDS.outline()
}

pub(crate) fn spec() -> Spec {
    NDS.spec()
}

pub(crate) fn face(label: &[u8]) -> CartFace {
    NDS.face(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_sound() {
        crate::models::picture::checks::sound(&NDS);
        assert_eq!(NDS.face_box(), (252, 266));
    }
}
