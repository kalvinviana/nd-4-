//! Raised black keys of the 3D view: a box per black key whose top shows the key's own pixels
//! from the plate texture.

use super::camera::WORLD_W;
use super::reproject::{subdivide, WTri};
use super::scene::{Footprint, PlateMap, Raised};
use crate::baked::BakedPanelLayout;
use egui::epaint::TextureId;
use egui::{pos2, Color32};

/// Black key height above the white keys, layout pixels.
/// ASSUMED: about 12 mm on the 2632 px plate, a usual piano-action black key step, by eye.
const BLACK_KEY_H_PX: f32 = 11.0;
/// Black key side colour. ASSUMED: by eye, near the baked key pixels.
const BLACK_KEY: Color32 = Color32::from_rgb(18, 22, 32);

/// One raised black key: its cap and its normalized plate rectangle `[x0, y0, x1, y1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlackKey {
    pub midi: u8,
    pub part: Raised,
    pub region: [f32; 4],
}

/// Every black key of the layout as a raised box.
pub fn black_keys(layout: &BakedPanelLayout, map: &PlateMap) -> Vec<BlackKey> {
    let u = WORLD_W / layout.chassis_px.width.max(1) as f32;
    layout
        .keys
        .iter()
        .filter(|k| k.black)
        .map(|k| {
            let hx = k.w * 0.5 * WORLD_W;
            let hy = k.h * 0.5 * 2.0 * map.half_h();
            BlackKey {
                midi: k.midi,
                part: Raised {
                    c: map.norm_to_world(k.x + k.w * 0.5, k.y + k.h * 0.5),
                    foot: Footprint::Box { hx, hy },
                    // Nothing painted rises with a key: its top comes from `plate_region`.
                    lift: [0.0, 0.0],
                    height: BLACK_KEY_H_PX * u,
                    color: BLACK_KEY,
                },
                region: [k.x, k.y, k.x + k.w, k.y + k.h],
            }
        })
        .collect()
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
    fn thirty_six_black_keys_stand_above_the_plate() {
        let layout: BakedPanelLayout = serde_json::from_str(BAKED_LAYOUT_JSON).unwrap();
        let keys = black_keys(&layout, &map());
        assert_eq!(keys.len(), 36);
        assert!(keys
            .iter()
            .all(|k| k.part.height > 0.0 && !k.part.lifts(k.part.c)));
        assert!(keys.iter().all(|k| k.part.hit(k.part.c)));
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
