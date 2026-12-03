//! Raised parts of the 3D panel (buttons and knobs), the body box, lighting and the plate <->
//! world mapping (`docs/specs/panel-3d.md`).

use super::camera::{Projector, WORLD_W};
use crate::baked::BakedPanelLayout;
use egui::{pos2, Color32, Pos2, Rect};

/// Button cap height above the plate, in layout pixels.
/// ASSUMED: about 6 mm on a 2632 px wide plate (~1.3 m): a typical pill-button travel, by eye.
const BUTTON_H_PX: f32 = 6.0;
/// Potentiometer cap height, layout pixels. ASSUMED: by eye, about twice a button.
const KNOB_H_PX: f32 = 15.0;
/// Endless encoder cap height, layout pixels. ASSUMED: by eye, a little lower than a pot.
const ENCODER_H_PX: f32 = 12.0;
/// Pot cap radius, layout pixels. ASSUMED: matches the drop shadow radius of `baked_view.rs` (14).
const KNOB_R_PX: f32 = 14.0;
/// Encoder cap radius, layout pixels. ASSUMED: matches `baked_view.rs` (13).
const ENCODER_R_PX: f32 = 13.0;
/// Radius around a knob centre whose painted shapes rise with the cap (sprite plus shadows).
/// ASSUMED: the 56 px cap sprite has its opaque part inside ~20 px.
const KNOB_LIFT_R_PX: f32 = 20.0;
/// Margin around a button whose painted shapes rise with it (the sprite is drawn 4 px larger).
/// ASSUMED: from `baked_view.rs` (`rect.expand(4.0 * scale_x)`).
const BUTTON_LIFT_PAD_PX: f32 = 4.0;
/// How far a pressed cap stays up (fraction of its height). ASSUMED: by eye.
pub const PRESSED_FRACTION: f32 = 0.4;
/// Body thickness below the plate, world units. ASSUMED: ~6 cm front edge on a 1.3 m body.
pub const BODY_DEPTH: f32 = 45.0;

/// Light direction (towards the light): from above, a bit in front and to the left.
/// ASSUMED: a soft studio key light, chosen by eye.
const LIGHT: [f32; 3] = [-0.35, 0.45, 0.82];

/// Footprint of a raised part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Footprint {
    /// Axis-aligned box with these half sizes.
    Box { hx: f32, hy: f32 },
    /// Cylinder with this radius.
    Disc { r: f32 },
}

/// A cap that stands above the plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raised {
    /// Centre in world space.
    pub c: [f32; 2],
    pub foot: Footprint,
    /// Half size of the square (box: per axis) whose painted shapes rise with this part.
    pub lift: [f32; 2],
    pub height: f32,
    /// Side wall colour before shading.
    pub color: Color32,
}

impl Raised {
    /// `true` when world point `p` is on the cap (used for clicks).
    pub fn hit(&self, p: [f32; 2]) -> bool {
        let (dx, dy) = (p[0] - self.c[0], p[1] - self.c[1]);
        match self.foot {
            Footprint::Box { hx, hy } => dx.abs() <= hx && dy.abs() <= hy,
            Footprint::Disc { r } => dx * dx + dy * dy <= r * r,
        }
    }

    /// `true` when a painted shape centred at `p` belongs to the cap.
    pub fn lifts(&self, p: [f32; 2]) -> bool {
        (p[0] - self.c[0]).abs() < self.lift[0] && (p[1] - self.c[1]).abs() < self.lift[1]
    }
}

/// Plate rectangle on screen (flat render) and the world size it maps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateMap {
    pub plate: Rect,
    /// Plate width / height.
    pub aspect: f32,
}

impl PlateMap {
    pub fn half_w(&self) -> f32 {
        WORLD_W * 0.5
    }

    pub fn half_h(&self) -> f32 {
        WORLD_W * 0.5 / self.aspect.max(0.01)
    }

    /// Flat (2D render) point to world `(x, y)`.
    pub fn to_world(self, p: Pos2) -> [f32; 2] {
        let nx = (p.x - self.plate.left()) / self.plate.width().max(1e-3);
        let ny = (p.y - self.plate.top()) / self.plate.height().max(1e-3);
        self.norm_to_world(nx, ny)
    }

    /// Normalized plate coordinates (`0..1`) to world `(x, y)`.
    pub fn norm_to_world(&self, nx: f32, ny: f32) -> [f32; 2] {
        [(nx - 0.5) * WORLD_W, (ny - 0.5) * 2.0 * self.half_h()]
    }

    /// World `(x, y)` back to the flat render.
    pub fn to_flat(self, w: [f32; 2]) -> Pos2 {
        let nx = w[0] / WORLD_W + 0.5;
        let ny = w[1] / (2.0 * self.half_h()) + 0.5;
        pos2(
            self.plate.left() + nx * self.plate.width(),
            self.plate.top() + ny * self.plate.height(),
        )
    }
}

/// Raised caps of every button and knob of the baked layout.
pub fn raised_parts(layout: &BakedPanelLayout, map: &PlateMap) -> Vec<Raised> {
    let u = WORLD_W / layout.chassis_px.width.max(1) as f32;
    let mut out = Vec::with_capacity(layout.buttons.len() + layout.knobs.len());
    for b in &layout.buttons {
        let c = map.norm_to_world(b.x + b.w * 0.5, b.y + b.h * 0.5);
        let hx = b.w * 0.5 * WORLD_W;
        let hy = b.h * 0.5 * 2.0 * map.half_h();
        let color = match b.variant.as_str() {
            "grey" => Color32::from_rgb(150, 156, 164),
            "accent" => Color32::from_rgb(38, 168, 178),
            _ => Color32::from_rgb(30, 34, 42),
        };
        out.push(Raised {
            c,
            foot: Footprint::Box { hx, hy },
            lift: [hx + BUTTON_LIFT_PAD_PX * u, hy + BUTTON_LIFT_PAD_PX * u],
            height: BUTTON_H_PX * u,
            color,
        });
    }
    for k in &layout.knobs {
        let c = map.norm_to_world(k.x + k.w * 0.5, k.y + k.h * 0.5);
        let (r, h) = if k.encoder {
            (ENCODER_R_PX, ENCODER_H_PX)
        } else {
            (KNOB_R_PX, KNOB_H_PX)
        };
        out.push(Raised {
            c,
            foot: Footprint::Disc { r: r * u },
            lift: [KNOB_LIFT_R_PX * u; 2],
            height: h * u,
            color: Color32::from_rgb(40, 43, 50),
        });
    }
    out
}

/// One lit, untextured world triangle.
pub type FlatTri = ([[f32; 3]; 3], Color32);

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `base` lit by [`LIGHT`] on a face with unit normal `n`.
pub fn shade(base: Color32, n: [f32; 3]) -> Color32 {
    let l = LIGHT;
    let len = dot(l, l).sqrt();
    let k = 0.42 + 0.58 * (dot(n, l) / len).max(0.0);
    Color32::from_rgba_unmultiplied(
        (base.r() as f32 * k) as u8,
        (base.g() as f32 * k) as u8,
        (base.b() as f32 * k) as u8,
        base.a(),
    )
}

/// Push the quad `a b c d` (counter-clockwise seen from outside) if it faces the eye.
fn quad(out: &mut Vec<FlatTri>, q: [[f32; 3]; 4], n: [f32; 3], base: Color32, eye: [f32; 3]) {
    if dot(n, sub(eye, q[0])) <= 0.0 {
        return;
    }
    let c = shade(base, n);
    out.push(([q[0], q[1], q[2]], c));
    out.push(([q[0], q[2], q[3]], c));
}

/// Side walls of a raised part of height `h`, plus a top fill under its painted cap.
pub fn walls(part: &Raised, h: f32, eye: [f32; 3]) -> Vec<FlatTri> {
    let mut out = Vec::new();
    let [cx, cy] = part.c;
    match part.foot {
        Footprint::Box { hx, hy } => {
            let (x0, x1, y0, y1) = (cx - hx, cx + hx, cy - hy, cy + hy);
            let p = |x: f32, y: f32, z: f32| [x, y, z];
            let sides = [
                (
                    [p(x0, y1, 0.0), p(x1, y1, 0.0), p(x1, y1, h), p(x0, y1, h)],
                    [0.0, 1.0, 0.0],
                ),
                (
                    [p(x1, y0, 0.0), p(x0, y0, 0.0), p(x0, y0, h), p(x1, y0, h)],
                    [0.0, -1.0, 0.0],
                ),
                (
                    [p(x0, y0, 0.0), p(x0, y1, 0.0), p(x0, y1, h), p(x0, y0, h)],
                    [-1.0, 0.0, 0.0],
                ),
                (
                    [p(x1, y1, 0.0), p(x1, y0, 0.0), p(x1, y0, h), p(x1, y1, h)],
                    [1.0, 0.0, 0.0],
                ),
            ];
            for (q, n) in sides {
                quad(&mut out, q, n, part.color, eye);
            }
            let top = [p(x0, y0, h), p(x1, y0, h), p(x1, y1, h), p(x0, y1, h)];
            quad(&mut out, top, [0.0, 0.0, 1.0], part.color, eye);
        }
        Footprint::Disc { r } => {
            const SEGS: usize = 24;
            let at = |i: usize| {
                let a = i as f32 / SEGS as f32 * std::f32::consts::TAU;
                (a.cos(), a.sin())
            };
            for i in 0..SEGS {
                let (c0, s0) = at(i);
                let (c1, s1) = at(i + 1);
                let mid = (i as f32 + 0.5) / SEGS as f32 * std::f32::consts::TAU;
                let n = [mid.cos(), mid.sin(), 0.0];
                let q = [
                    [cx + r * c1, cy + r * s1, 0.0],
                    [cx + r * c0, cy + r * s0, 0.0],
                    [cx + r * c0, cy + r * s0, h],
                    [cx + r * c1, cy + r * s1, h],
                ];
                quad(&mut out, q, n, part.color, eye);
            }
            let c = shade(part.color, [0.0, 0.0, 1.0]);
            for i in 0..SEGS {
                let (c0, s0) = at(i);
                let (c1, s1) = at(i + 1);
                out.push((
                    [
                        [cx, cy, h],
                        [cx + r * c0, cy + r * s0, h],
                        [cx + r * c1, cy + r * s1, h],
                    ],
                    c,
                ));
            }
        }
    }
    out
}

/// Body color of the chassis sides. ASSUMED: the dark navy of the plate rim, by eye.
const BODY: Color32 = Color32::from_rgb(22, 30, 46);

/// Soft floor shadow and the visible sides of the body box under the plate.
pub fn body(map: &PlateMap, eye: [f32; 3]) -> Vec<FlatTri> {
    let (hw, hh, t) = (map.half_w(), map.half_h(), BODY_DEPTH);
    let mut out = Vec::new();
    // Floor shadow: three growing translucent slabs.
    for (grow, alpha) in [(36.0, 26u8), (20.0, 46), (8.0, 70)] {
        let (x0, x1, y0, y1, z) = (-hw - grow, hw + grow, -hh - grow * 0.6, hh + grow, -t);
        let c = Color32::from_black_alpha(alpha);
        out.push(([[x0, y0, z], [x1, y0, z], [x1, y1, z]], c));
        out.push(([[x0, y0, z], [x1, y1, z], [x0, y1, z]], c));
    }
    let p = |x: f32, y: f32, z: f32| [x, y, z];
    let sides = [
        (
            [
                p(-hw, hh, -t),
                p(hw, hh, -t),
                p(hw, hh, 0.0),
                p(-hw, hh, 0.0),
            ],
            [0.0, 1.0, 0.0],
        ),
        (
            [
                p(hw, -hh, -t),
                p(-hw, -hh, -t),
                p(-hw, -hh, 0.0),
                p(hw, -hh, 0.0),
            ],
            [0.0, -1.0, 0.0],
        ),
        (
            [
                p(-hw, -hh, -t),
                p(-hw, hh, -t),
                p(-hw, hh, 0.0),
                p(-hw, -hh, 0.0),
            ],
            [-1.0, 0.0, 0.0],
        ),
        (
            [
                p(hw, hh, -t),
                p(hw, -hh, -t),
                p(hw, -hh, 0.0),
                p(hw, hh, 0.0),
            ],
            [1.0, 0.0, 0.0],
        ),
    ];
    for (q, n) in sides {
        quad(&mut out, q, n, BODY, eye);
    }
    out
}

/// How far a played key goes down, in world units.
/// ASSUMED: 3 layout pixels, by eye (a visible dip, not the real 10 mm key travel).
pub fn key_travel(layout: &BakedPanelLayout) -> f32 {
    3.0 * WORLD_W / layout.chassis_px.width.max(1) as f32
}

/// Parts sorted far to near for the painter's algorithm.
pub fn far_to_near(parts: &[Raised], pr: &Projector) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..parts.len()).collect();
    idx.sort_by(|&a, &b| {
        let da = pr.depth([parts[a].c[0], parts[a].c[1], 0.0]);
        let db = pr.depth([parts[b].c[0], parts[b].c[1], 0.0]);
        db.total_cmp(&da)
    });
    idx
}

#[cfg(test)]
mod tests {
    use super::super::camera::Camera;
    use super::*;
    use crate::baked::BAKED_LAYOUT_JSON;
    use egui::vec2;

    fn map() -> PlateMap {
        PlateMap {
            plate: Rect::from_min_size(pos2(10.0, 20.0), vec2(2632.0, 650.0)),
            aspect: 2632.0 / 650.0,
        }
    }

    #[test]
    fn plate_map_round_trips_and_centres_the_plate() {
        let m = map();
        let c = m.to_world(m.plate.center());
        assert!(c[0].abs() < 1e-3 && c[1].abs() < 1e-3);
        let p = pos2(300.0, 500.0);
        let back = m.to_flat(m.to_world(p));
        assert!((back - p).length() < 1e-2);
        assert!((m.to_world(m.plate.right_bottom())[1] - m.half_h()).abs() < 1e-3);
    }

    #[test]
    fn every_button_and_knob_gets_a_raised_cap() {
        let layout: BakedPanelLayout = serde_json::from_str(BAKED_LAYOUT_JSON).unwrap();
        let m = map();
        let parts = raised_parts(&layout, &m);
        assert_eq!(parts.len(), layout.buttons.len() + layout.knobs.len());
        // The master level knob centre is on its own cap and lifts its sprite.
        let k = &layout.knobs[0];
        let c = m.norm_to_world(k.x + k.w * 0.5, k.y + k.h * 0.5);
        let cap = &parts[layout.buttons.len()];
        assert!(cap.hit(c) && cap.lifts(c));
        assert!(cap.height > parts[0].height);
        for p in &parts {
            assert!(p.c[0].abs() <= m.half_w() && p.c[1].abs() <= m.half_h());
        }
    }

    #[test]
    fn walls_face_the_camera_and_body_shows_its_front() {
        let pr = Projector::new(
            &Camera::default(),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 700.0)),
            500.0,
            123.5,
            BODY_DEPTH,
        );
        let eye = pr.eye();
        let b = Raised {
            c: [0.0, 0.0],
            foot: Footprint::Box { hx: 10.0, hy: 5.0 },
            lift: [12.0, 7.0],
            height: 3.0,
            color: Color32::GRAY,
        };
        // Front wall + top, two sides at most: never the back wall from the front camera.
        let w = walls(&b, 3.0, eye);
        assert!(w.len() <= 8 && w.len() >= 4, "{}", w.len());
        assert!(!w
            .iter()
            .any(|(t, _)| t.iter().all(|v| (v[1] + 5.0).abs() < 1e-3)));
        let body = body(&map(), eye);
        assert!(body.len() >= 6 + 2);
        let d = Raised {
            foot: Footprint::Disc { r: 4.0 },
            ..b
        };
        assert!(walls(&d, 3.0, eye).len() > 24);
    }

    #[test]
    fn key_travel_is_three_layout_pixels() {
        let layout: BakedPanelLayout = serde_json::from_str(BAKED_LAYOUT_JSON).unwrap();
        let t = key_travel(&layout);
        assert!((t - 3.0 * WORLD_W / 2632.0).abs() < 1e-4);
    }

    #[test]
    fn shading_brightens_faces_towards_the_light() {
        let up = shade(Color32::from_gray(200), [0.0, 0.0, 1.0]);
        let back = shade(Color32::from_gray(200), [0.0, -1.0, 0.0]);
        assert!(up.r() > back.r());
        assert_eq!(back.r(), (200.0 * 0.42) as u8);
    }

    #[test]
    fn far_parts_come_first() {
        let pr = Projector::new(
            &Camera::default(),
            Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 700.0)),
            500.0,
            123.5,
            BODY_DEPTH,
        );
        let a = Raised {
            c: [0.0, 100.0],
            foot: Footprint::Disc { r: 4.0 },
            lift: [5.0; 2],
            height: 3.0,
            color: Color32::GRAY,
        };
        let b = Raised {
            c: [0.0, -100.0],
            ..a
        };
        assert_eq!(far_to_near(&[a, b], &pr), vec![1, 0]);
    }
}
