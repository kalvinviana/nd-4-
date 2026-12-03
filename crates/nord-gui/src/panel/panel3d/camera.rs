//! Orbit camera and pin-hole projection of the 3D panel view (`docs/specs/panel-3d.md`).
//!
//! World space: the plate lies in the plane `z = 0`, centred on the origin, `x` to the right,
//! `y` towards the player (the keybed side), `z` up. One world unit is `WORLD_W / plate width`.

use egui::{pos2, Pos2, Rect};

/// Width of the plate in world units.
/// ASSUMED: arbitrary scale; only ratios matter (heights are given in plate layout pixels).
pub const WORLD_W: f32 = 1000.0;

/// Camera distance from the plate centre, in plate widths.
/// ASSUMED: 2.2 keeps every corner in front of the camera at all pitches and gives a mild
/// perspective, like a photo taken from a few metres away; tuned by eye on screenshots.
const DIST_IN_WIDTHS: f32 = 2.2;

/// Highest pitch (radians): just short of eye level, so the plate never turns edge-on.
const MAX_PITCH: f32 = 1.35;

/// Saved camera angles of the 3D view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Turn around the vertical axis, radians (`0` = straight in front).
    pub yaw: f32,
    /// Tilt from the top view (`0`) towards the player's eye (`MAX_PITCH`), radians.
    pub pitch: f32,
    /// Extra zoom on top of the fitted size (`1` = whole keyboard fits the view).
    pub zoom: f32,
}

/// Fixed camera positions offered in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Standing in front of the keyboard.
    Front,
    /// Three-quarter view from the left.
    Side,
    /// Straight from above (like the flat panel).
    Top,
}

impl Preset {
    /// All presets, in bar order.
    pub const ALL: [Preset; 3] = [Preset::Front, Preset::Side, Preset::Top];

    /// Parse `front`, `side` or `top` (command line).
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "front" => Some(Self::Front),
            "side" => Some(Self::Side),
            "top" => Some(Self::Top),
            _ => None,
        }
    }

    /// Short bar label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Front => "FRONT",
            Self::Side => "SIDE",
            Self::Top => "TOP",
        }
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::preset(Preset::Front)
    }
}

impl Camera {
    /// Camera for one of the bar presets.
    pub fn preset(p: Preset) -> Self {
        // ASSUMED: angles chosen by eye on screenshots of the 3D view.
        match p {
            Preset::Front => Self {
                yaw: 0.0,
                pitch: 0.95,
                zoom: 1.0,
            },
            Preset::Side => Self {
                yaw: 0.42,
                pitch: 0.9,
                zoom: 1.0,
            },
            Preset::Top => Self {
                yaw: 0.0,
                pitch: 0.12,
                zoom: 1.0,
            },
        }
    }

    /// Orbit by a screen drag of `dx`, `dy` points.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx * 0.005).clamp(-1.2, 1.2);
        self.pitch = (self.pitch + dy * 0.005).clamp(0.0, MAX_PITCH);
    }

    /// Multiply the zoom by `factor` (pinch or Ctrl+scroll), kept in a sane range.
    pub fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.6, 4.0);
    }
}

/// Projection for one frame: world point to screen point and back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projector {
    center: Pos2,
    f: f32,
    d: f32,
    sin_p: f32,
    cos_p: f32,
    sin_y: f32,
    cos_y: f32,
}

impl Projector {
    /// Projector that fits the box `[-half_w, half_w] x [-half_h, half_h] x [-depth, 0]` into
    /// `view`, then applies the camera zoom.
    pub fn new(cam: &Camera, view: Rect, half_w: f32, half_h: f32, depth: f32) -> Self {
        let pitch = cam.pitch.clamp(0.0, MAX_PITCH);
        let mut p = Self {
            center: Pos2::ZERO,
            f: 1.0,
            d: DIST_IN_WIDTHS * WORLD_W,
            sin_p: pitch.sin(),
            cos_p: pitch.cos(),
            sin_y: cam.yaw.sin(),
            cos_y: cam.yaw.cos(),
        };
        let mut bb = Rect::NOTHING;
        for x in [-half_w, half_w] {
            for y in [-half_h, half_h] {
                for z in [0.0, -depth] {
                    if let Some((s, _)) = p.project([x, y, z]) {
                        bb.extend_with(s);
                    }
                }
            }
        }
        if !bb.is_positive() {
            return p;
        }
        let fit = (0.94 * view.width() / bb.width()).min(0.9 * view.height() / bb.height());
        p.f = fit * cam.zoom.max(0.01);
        p.center = view.center() - bb.center().to_vec2() * p.f;
        p
    }

    /// Rotate by yaw, then return `(x, y, depth)` in camera space (before the divide).
    fn cam_space(&self, w: [f32; 3]) -> (f32, f32, f32) {
        let x = w[0] * self.cos_y - w[1] * self.sin_y;
        let y = w[0] * self.sin_y + w[1] * self.cos_y;
        let sy = y * self.cos_p - w[2] * self.sin_p;
        let depth = self.d - w[2] * self.cos_p - y * self.sin_p;
        (x, sy, depth)
    }

    /// Screen point and depth of world point `w`; `None` behind the camera.
    pub fn project(&self, w: [f32; 3]) -> Option<(Pos2, f32)> {
        let (x, y, depth) = self.cam_space(w);
        (depth > 1.0).then(|| {
            (
                pos2(
                    self.center.x + self.f * x / depth,
                    self.center.y + self.f * y / depth,
                ),
                depth,
            )
        })
    }

    /// Depth only (for back-to-front sorting).
    pub fn depth(&self, w: [f32; 3]) -> f32 {
        self.cam_space(w).2
    }

    /// World `(x, y)` where the ray through screen point `s` meets the plane `z = h`.
    pub fn unproject(&self, s: Pos2, h: f32) -> Option<[f32; 2]> {
        let u = (s.x - self.center.x) / self.f;
        let v = (s.y - self.center.y) / self.f;
        let den = self.cos_p + v * self.sin_p;
        if den.abs() < 1e-6 {
            return None;
        }
        let y = (v * (self.d - h * self.cos_p) + h * self.sin_p) / den;
        let depth = self.d - h * self.cos_p - y * self.sin_p;
        if depth <= 1.0 {
            return None;
        }
        let x = u * depth;
        Some([
            x * self.cos_y + y * self.sin_y,
            -x * self.sin_y + y * self.cos_y,
        ])
    }

    /// Camera position in world space (for back-face culling and lighting).
    pub fn eye(&self) -> [f32; 3] {
        let y = self.d * self.sin_p;
        [y * self.sin_y, y * self.cos_y, self.d * self.cos_p]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    fn view() -> Rect {
        Rect::from_min_size(pos2(0.0, 40.0), vec2(1600.0, 700.0))
    }

    #[test]
    fn unproject_inverts_project_at_any_height() {
        for p in [Preset::Front, Preset::Side, Preset::Top] {
            let cam = Camera::preset(p);
            let pr = Projector::new(&cam, view(), 500.0, 125.0, 40.0);
            for w in [[0.0, 0.0, 0.0], [-480.0, 110.0, 0.0], [300.0, -90.0, 9.0]] {
                let (s, _) = pr.project(w).unwrap();
                let back = pr.unproject(s, w[2]).unwrap();
                assert!((back[0] - w[0]).abs() < 0.05, "{p:?} {w:?} -> {back:?}");
                assert!((back[1] - w[1]).abs() < 0.05, "{p:?} {w:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn fitted_box_stays_inside_view_and_front_edge_is_wider() {
        let cam = Camera::default();
        let pr = Projector::new(&cam, view(), 500.0, 125.0, 40.0);
        let corners = [
            [-500.0, -125.0],
            [500.0, -125.0],
            [-500.0, 125.0],
            [500.0, 125.0],
        ];
        let s: Vec<Pos2> = corners
            .iter()
            .map(|c| pr.project([c[0], c[1], 0.0]).unwrap().0)
            .collect();
        for p in &s {
            assert!(view().expand(1.0).contains(*p), "{p:?}");
        }
        // Perspective: the edge near the player looks wider than the far edge.
        assert!(s[3].x - s[2].x > s[1].x - s[0].x);
        // The far edge is drawn above the near edge.
        assert!(s[0].y < s[2].y);
    }

    #[test]
    fn eye_is_in_front_and_above_and_raised_points_move_up() {
        let pr = Projector::new(&Camera::default(), view(), 500.0, 125.0, 40.0);
        let e = pr.eye();
        assert!(e[1] > 0.0 && e[2] > 0.0);
        let low = pr.project([0.0, 0.0, 0.0]).unwrap().0;
        let high = pr.project([0.0, 0.0, 20.0]).unwrap().0;
        assert!(high.y < low.y);
    }

    #[test]
    fn presets_parse_and_label() {
        for p in Preset::ALL {
            assert_eq!(Preset::parse(&p.label().to_lowercase()), Some(p));
        }
        assert_eq!(Preset::parse("nope"), None);
    }

    #[test]
    fn orbit_and_zoom_are_clamped() {
        let mut c = Camera::default();
        c.orbit(-1e6, 1e6);
        assert!(c.yaw <= 1.2 && c.pitch <= MAX_PITCH);
        c.zoom_by(100.0);
        assert_eq!(c.zoom, 4.0);
        c.zoom_by(1e-6);
        assert_eq!(c.zoom, 0.6);
    }
}
