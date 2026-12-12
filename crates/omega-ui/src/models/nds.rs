//! The DS game card: pixel art of the project's own (assets/nds_cart.png, see
//! [`super::picture`]), drawn to the shapes of a flat line drawing of the card: the grey
//! plastic with its dark rim, the white sticker in its recess with white bands over and under
//! the game's art, NINTENDO DS on the top one in pixel letters, the top band's foot sloping down
//! from the sides to two shoulders with a raised tab between them, the sticker's corner cut
//! bottom left, and the arrow under it. The game's art shows through the well between the
//! bands; the bands and the plastic are the picture's own.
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

/// The well the game's art shows through, in the picture's pixels: under the top band's foot
/// and over the bottom band.
const WELL: (u32, u32, u32, u32) = (15, 30, 96, 71);

/// The sticker the well is cut in, in the picture's pixels, from its top to its foot: a scan of
/// the whole sticker keeps only the rows the well shows.
const STICKER_TOP: u32 = 10;
const STICKER_FOOT: u32 = 115;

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

/// Which share of a scan's rows its art takes, top to foot: all of a scan of the art alone,
/// and the rows under the band and over the foot of a scan of the whole sticker, which is
/// taller than it is wide where the art alone is half as wide again as it is tall.
pub fn art_rows(sw: u32, sh: u32) -> (f32, f32) {
    if sw == 0 || sh == 0 || (sw as f32 / sh as f32) > 1.1 {
        return (0.0, 1.0);
    }
    let tall = (STICKER_FOOT - STICKER_TOP) as f32;
    let (_, y, _, h) = WELL;
    (
        (y - STICKER_TOP) as f32 / tall,
        (y + h - STICKER_TOP) as f32 / tall,
    )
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

    #[test]
    fn a_whole_sticker_keeps_only_the_rows_of_its_art() {
        assert_eq!(art_rows(400, 300), (0.0, 1.0));
        let (top, foot) = art_rows(386, 424);
        assert!(top > 0.1 && top < 0.2, "{top}");
        assert!(foot > 0.8 && foot < 0.95, "{foot}");
    }
}
