//! The carts drawn from a pixel-art picture of the project's own (assets/*_cart.png and
//! pocket.png): the NES and Famicom carts, the Mega Drive cart, the DS card and a port's
//! handheld. Each picture is drawn at half the size its face stands at and shown at exactly
//! twice that, each of its pixels a two by two block of the face, never smoothed. Its label
//! well is clear but for a pixel or two of shadow inside its edge, so the game's label, laid
//! under the picture, shows through it and the plastic round it stays the picture's own.

use std::sync::OnceLock;

use crate::cart::{Board, CartFace, Spec};
use crate::silhouette::{depth_map, Detail};

/// How many of the face's pixels each of a picture's takes across and down.
pub const SCALE: u32 = 2;

pub(crate) struct Picture {
    png: &'static [u8],
    /// The picture's size, in its own pixels.
    w: u32,
    h: u32,
    /// The well the label shows through, in the picture's pixels.
    well: (u32, u32, u32, u32),
    /// The outline, in the picture's pixels, clockwise from the top left.
    outline: &'static [(f32, f32)],
    board: Board,
    art: OnceLock<Vec<u8>>,
    mask: OnceLock<Vec<u8>>,
    depth: OnceLock<Vec<u8>>,
    detail: OnceLock<Detail>,
}

impl Picture {
    pub(crate) const fn new(
        png: &'static [u8],
        (w, h): (u32, u32),
        well: (u32, u32, u32, u32),
        outline: &'static [(f32, f32)],
        board: Board,
    ) -> Picture {
        Picture {
            png,
            w,
            h,
            well,
            outline,
            board,
            art: OnceLock::new(),
            mask: OnceLock::new(),
            depth: OnceLock::new(),
            detail: OnceLock::new(),
        }
    }

    /// The face's size, in its pixels.
    pub(crate) const fn face_box(&self) -> (u32, u32) {
        (self.w * SCALE, self.h * SCALE)
    }

    /// The well, in the face's pixels: where a label goes.
    pub(crate) fn label_rect(&self) -> (u32, u32, u32, u32) {
        let (x, y, w, h) = self.well;
        (x * SCALE, y * SCALE, w * SCALE, h * SCALE)
    }

    /// The outline in drawing units, 240 across as every cart's drawing is, and the drawing's
    /// size.
    pub(crate) fn outline(&self) -> (Vec<(f32, f32)>, (f32, f32)) {
        let k = 240.0 / self.w as f32;
        let points = self.outline.iter().map(|&(x, y)| (x * k, y * k)).collect();
        (points, (240.0, self.h as f32 * k))
    }

    /// The picture at the face's size, each of its pixels a block of the face's.
    pub(crate) fn art(&self) -> &[u8] {
        self.art.get_or_init(|| {
            let (fw, fh) = self.face_box();
            let Some((rgba, w, h)) = crate::art::decode_bytes(self.png) else {
                return vec![0; (fw * fh * 4) as usize];
            };
            let mut out = vec![0u8; (fw * fh * 4) as usize];
            for y in 0..fh {
                for x in 0..fw {
                    let (sx, sy) = ((x / SCALE).min(w - 1), (y / SCALE).min(h - 1));
                    let from = ((sy * w + sx) * 4) as usize;
                    let to = ((y * fw + x) * 4) as usize;
                    out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
                }
            }
            out
        })
    }

    /// The cart's cover: the picture's, its well counted in, so the label is part of the cart.
    fn mask(&'static self) -> &'static [u8] {
        let me = self;
        me.mask.get_or_init(|| {
            let (fw, _) = me.face_box();
            let (lx, ly, lw, lh) = me.label_rect();
            me.art()
                .chunks_exact(4)
                .enumerate()
                .map(|(i, px)| {
                    let (x, y) = (i as u32 % fw, i as u32 / fw);
                    match x >= lx && x < lx + lw && y >= ly && y < ly + lh {
                        true => 255,
                        false => px[3],
                    }
                })
                .collect()
        })
    }

    fn depth(&'static self) -> &'static [u8] {
        let me = self;
        me.depth.get_or_init(|| {
            let (fw, fh) = me.face_box();
            depth_map(me.mask(), fw as usize, fh as usize)
        })
    }

    fn detail(&'static self) -> &'static Detail {
        let me = self;
        me.detail.get_or_init(|| {
            let (fw, fh) = me.face_box();
            Detail::blank(fw, fh)
        })
    }

    /// How the face is laid out.
    pub(crate) fn spec(&'static self) -> Spec {
        let (w, h) = self.face_box();
        let label = self.label_rect();
        Spec {
            w,
            h,
            label,
            label_round: 0,
            mask: self.mask(),
            depth: self.depth(),
            detail: self.detail(),
            max_h: (label.3 - 2 * crate::cart::PAD) as f32,
            rim: 0,
            board: self.board,
        }
    }

    /// The face: `label`, the art the well shows, `label_rect()`'s size, with the picture laid
    /// over it, its plastic opaque and its well's shadow part of the way.
    pub(crate) fn face(&self, label: &[u8]) -> CartFace {
        let (fw, fh) = self.face_box();
        let (lx, ly, lw, lh) = self.label_rect();
        let mut rgba = vec![0u8; (fw * fh * 4) as usize];
        for y in 0..lh {
            let from = (y * lw * 4) as usize;
            let to = (((ly + y) * fw + lx) * 4) as usize;
            rgba[to..to + (lw * 4) as usize]
                .copy_from_slice(&label[from..from + (lw * 4) as usize]);
        }
        for (d, s) in rgba.chunks_exact_mut(4).zip(self.art().chunks_exact(4)) {
            let a = s[3] as u32;
            if a == 0 {
                continue;
            }
            let under = d[3] as u32 * (255 - a) / 255;
            let out = a + under;
            for c in 0..3 {
                d[c] = ((s[c] as u32 * a + d[c] as u32 * under + out / 2) / out) as u8;
            }
            d[3] = out as u8;
        }
        CartFace { rgba, w: fw, h: fh }
    }
}

#[cfg(test)]
pub(crate) mod checks {
    use super::*;

    /// What every picture must be: decoded at twice its size, its well clear in the middle
    /// and covered by the mask, its outline inside the drawing, and a label showing through the
    /// well of its face.
    pub(crate) fn sound(p: &'static Picture) {
        let (fw, fh) = p.face_box();
        assert_eq!(
            p.art().len(),
            (fw * fh * 4) as usize,
            "the picture did not decode"
        );
        let at = |x: u32, y: u32| p.art()[((y * fw + x) * 4 + 3) as usize];
        let (lx, ly, lw, lh) = p.label_rect();
        assert!(lx + lw <= fw && ly + lh <= fh, "the well runs off the face");
        assert_eq!(
            at(lx + lw / 2, ly + lh / 2),
            0,
            "the well's middle is not clear"
        );
        assert_eq!(p.mask()[((ly + lh / 2) * fw + lx + lw / 2) as usize], 255);
        // each of the picture's pixels is a two by two block
        for (x, y) in [(lx.saturating_sub(4), ly + lh / 2), (fw / 2, fh - 2)] {
            let (x, y) = (x / 2 * 2, y / 2 * 2);
            let px = |x: u32, y: u32| &p.art()[((y * fw + x) * 4) as usize..][..4];
            assert_eq!(px(x, y), px(x + 1, y + 1), "not a block at {x},{y}");
        }
        let (points, (w, h)) = p.outline();
        assert_eq!(w, 240.0);
        assert!(points.len() >= 4);
        assert!(points
            .iter()
            .all(|&(x, y)| (0.0..=w + 0.01).contains(&x) && (0.0..=h + 0.01).contains(&y)));
        let red: Vec<u8> = [255, 0, 0, 255].repeat((lw * lh) as usize);
        let face = p.face(&red);
        let shown = &face.rgba[(((ly + lh / 2) * fw + lx + lw / 2) * 4) as usize..][..4];
        assert_eq!(
            shown,
            &[255, 0, 0, 255],
            "the label does not show through the well"
        );
    }
}
