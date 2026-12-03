//! Raised keys of the 3D view: a box per key whose top shows the key's own pixels from the plate
//! texture; white keys stand on the plate, black keys above them.

use super::camera::WORLD_W;
use super::reproject::{subdivide, WTri};
use super::scene::{Footprint, PlateMap, Raised};
use crate::baked::BakedPanelLayout;
use egui::epaint::TextureId;
use egui::{pos2, Color32};

/// White key height above the plate, layout pixels.
/// ASSUMED: by eye, enough to show the key fronts without hiding the panel behind them.
const WHITE_KEY_H_PX: f32 = 8.0;
/// Black key height above the white keys, layout pixels.
/// ASSUMED: about 12 mm on the 2632 px plate, a usual piano-action black key step, by eye.
const BLACK_KEY_H_PX: f32 = 11.0;
/// Key side colours. ASSUMED: by eye, near the baked key pixels.
const BLACK_KEY: Color32 = Color32::from_rgb(18, 22, 32);
const WHITE_KEY: Color32 = Color32::from_rgb(222, 216, 196);
/// Top tint of a pressed white key (the CSS `.key-white.active` colour `#c5e8e5`).
/// VERIFIED: same colour as the flat panel's pressed key, `baked_view.rs`.
pub const PRESSED_WHITE: Color32 = Color32::from_rgb(0xc5, 0xe8, 0xe5);
/// Top tint of a pressed black key. ASSUMED: by eye, a darker key.
pub const PRESSED_BLACK: Color32 = Color32::from_rgb(150, 160, 175);

/// One raised key: its cap and its normalized plate rectangle `[x0, y0, x1, y1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub midi: u8,
    pub black: bool,
    pub part: Raised,
    pub region: [f32; 4],
}

/// Every key of the layout as a raised box: all white keys first, then the black keys (the
/// order they must be drawn in).
pub fn keys(layout: &BakedPanelLayout, map: &PlateMap) -> Vec<Key> {
    let u = WORLD_W / layout.chassis_px.width.max(1) as f32;
    let mut out: Vec<Key> = layout
        .keys
        .iter()
        .map(|k| {
            let hx = k.w * 0.5 * WORLD_W;
            let hy = k.h * 0.5 * 2.0 * map.half_h();
            let (height, color) = if k.black {
                (WHITE_KEY_H_PX + BLACK_KEY_H_PX, BLACK_KEY)
            } else {
                (WHITE_KEY_H_PX, WHITE_KEY)
            };
            Key {
                midi: k.midi,
                black: k.black,
                part: Raised {
                    c: map.norm_to_world(k.x + k.w * 0.5, k.y + k.h * 0.5),
                    foot: Footprint::Box { hx, hy },
                    // Nothing painted rises with a key: its top comes from `plate_region`.
                    lift: [0.0, 0.0],
                    height: height * u,
                    color,
                },
                region: [k.x, k.y, k.x + k.w, k.y + k.h],
            }
        })
        .collect();
    out.sort_by_key(|k| k.black);
    out
}

/// Tint every triangle of a key top (pressed keys).
pub fn tint(tris: &mut [WTri], c: Color32) {
    for t in tris {
        t.col = [c; 3];
    }
}

/// Plate tile as `(texture, u_start, u_end)`.
pub type Tile = (TextureId, f32, f32);

/// Textured triangles showing the plate pixels of normalized region `r` (split for perspective).
pub fn plate_region(tiles: &[Tile], r: [f32; 4], map: &PlateMap) -> Vec<WTri> {
    let mut out = Vec::new();
    for &(tex, u0, u1) in tiles {
        let x0 = r[0].max(u0);
        let x1 = r[2].min(u1);
        if x1 <= x0 {
            continue;
        }
        let span = (u1 - u0).max(1e-6);
        let corner = |nx: f32, ny: f32| (map.norm_to_world(nx, ny), pos2((nx - u0) / span, ny));
        let q = [
            corner(x0, r[1]),
            corner(x1, r[1]),
            corner(x1, r[3]),
            corner(x0, r[3]),
        ];
        for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
            let t = WTri {
                tex,
                p: [q[a].0, q[b].0, q[c].0],
                uv: [q[a].1, q[b].1, q[c].1],
                col: [Color32::WHITE; 3],
            };
            subdivide(t, 0, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baked::BAKED_LAYOUT_JSON;
    use egui::{vec2, Rect};

    fn map() -> PlateMap {
        PlateMap {
            plate: Rect::from_min_size(pos2(0.0, 0.0), vec2(2632.0, 650.0)),
            aspect: 2632.0 / 650.0,
        }
    }

    #[test]
    fn white_keys_come_first_and_black_keys_stand_higher() {
        let layout: BakedPanelLayout = serde_json::from_str(BAKED_LAYOUT_JSON).unwrap();
        let ks = keys(&layout, &map());
        assert_eq!(ks.len(), 88);
        assert_eq!(ks.iter().filter(|k| k.black).count(), 36);
        let first_black = ks.iter().position(|k| k.black).unwrap();
        assert!(ks[first_black..].iter().all(|k| k.black));
        assert!(ks[first_black].part.height > ks[0].part.height);
        assert!(ks
            .iter()
            .all(|k| k.part.height > 0.0 && !k.part.lifts(k.part.c)));
        assert!(ks.iter().all(|k| k.part.hit(k.part.c)));
        let mut t = plate_region(&[(TextureId::User(1), 0.0, 1.0)], ks[0].region, &map());
        tint(&mut t, PRESSED_WHITE);
        assert!(t.iter().all(|w| w.col == [PRESSED_WHITE; 3]));
    }

    #[test]
    fn region_spanning_two_tiles_is_cut_at_the_seam() {
        let tiles = [
            (TextureId::User(1), 0.0, 0.5),
            (TextureId::User(2), 0.5, 1.0),
        ];
        let tris = plate_region(&tiles, [0.49, 0.8, 0.51, 0.9], &map());
        assert!(tris.iter().any(|t| t.tex == TextureId::User(1)));
        assert!(tris.iter().any(|t| t.tex == TextureId::User(2)));
        for t in &tris {
            for uv in t.uv {
                assert!((-1e-4..=1.0001).contains(&uv.x) && (0.79..=0.91).contains(&uv.y));
            }
        }
        assert!(plate_region(&tiles, [0.6, 0.0, 0.6, 0.1], &map()).is_empty());
    }
}
