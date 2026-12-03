//! Pointer mapping of the 3D view: screen points on the 3D picture go back to the flat panel
//! before egui handles them (`docs/specs/panel-3d.md`).

use super::camera::Projector;
use super::scene::{PlateMap, Raised};
use egui::{pos2, Context, Event, Id, Pos2, Rect};
use std::sync::Arc;

/// What the input hook needs from the last 3D frame.
#[derive(Clone)]
pub(super) struct Frame3d {
    pub(super) view: Rect,
    pub(super) proj: Projector,
    pub(super) map: PlateMap,
    /// Raised parts, nearest first, with the height they were drawn at.
    pub(super) parts: Arc<Vec<Raised>>,
}

/// Pointer bookkeeping of the input hook between frames.
#[derive(Clone, Copy, Default)]
pub(super) struct Hook {
    secondary: bool,
    captured: bool,
    last: Option<Pos2>,
    pub(super) orbit: egui::Vec2,
}

pub(super) fn frame_id() -> Id {
    Id::new("ns4_panel3d_frame")
}

pub(super) fn hook_id() -> Id {
    Id::new("ns4_panel3d_hook")
}

impl Frame3d {
    /// Flat panel point under screen point `s`: the nearest raised cap first, then the plate.
    pub(super) fn to_flat(&self, s: Pos2) -> Option<Pos2> {
        for p in self.parts.iter() {
            if let Some(w) = self.proj.unproject(s, p.height) {
                if p.hit(w) {
                    return Some(self.map.to_flat(w));
                }
            }
        }
        self.proj.unproject(s, 0.0).map(|w| self.map.to_flat(w))
    }
}

/// A point no widget is at (the pointer is off the keyboard).
const NOWHERE: Pos2 = pos2(-50_000.0, -50_000.0);

/// Map pointer events from the 3D picture onto the flat panel. Called from
/// `eframe::App::raw_input_hook`, before egui handles the frame's input. A right-button drag
/// turns the camera instead.
pub fn rewrite_input(ctx: &Context, raw: &mut egui::RawInput) {
    let Some(frame) = ctx.data(|d| d.get_temp::<Frame3d>(frame_id())) else {
        return;
    };
    let mut hook = ctx
        .data(|d| d.get_temp::<Hook>(hook_id()))
        .unwrap_or_default();
    for ev in &mut raw.events {
        match ev {
            Event::PointerMoved(p) => {
                if hook.secondary {
                    if let Some(last) = hook.last {
                        hook.orbit += *p - last;
                    }
                }
                hook.last = Some(*p);
                if hook.captured || frame.view.contains(*p) {
                    *p = frame.to_flat(*p).unwrap_or(NOWHERE);
                }
            }
            Event::PointerButton {
                pos,
                button,
                pressed,
                ..
            } => {
                let inside = frame.view.contains(*pos);
                let map_it = inside || hook.captured;
                match button {
                    egui::PointerButton::Secondary => hook.secondary = *pressed && inside,
                    egui::PointerButton::Primary => hook.captured = *pressed && inside,
                    _ => {}
                }
                if map_it {
                    *pos = frame.to_flat(*pos).unwrap_or(NOWHERE);
                }
            }
            Event::Touch { pos, .. } if frame.view.contains(*pos) => {
                *pos = frame.to_flat(*pos).unwrap_or(NOWHERE);
            }
            Event::PointerGone => {
                hook.last = None;
                hook.secondary = false;
            }
            _ => {}
        }
    }
    ctx.data_mut(|d| d.insert_temp(hook_id(), hook));
}

/// Forget the 3D frame so [`rewrite_input`] leaves the pointer alone (flat view).
pub fn forget(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<Frame3d>(frame_id());
        d.remove::<Hook>(hook_id());
    });
}

#[cfg(test)]
mod tests {
    use super::super::camera::Camera;
    use super::super::scene::Footprint;
    use super::*;
    use egui::{vec2, Color32};

    fn frame() -> Frame3d {
        let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 800.0));
        let map = PlateMap {
            plate: view,
            aspect: 2.0,
        };
        let proj = Projector::new(&Camera::default(), view, map.half_w(), map.half_h(), 40.0);
        let cap = Raised {
            c: [0.0, 0.0],
            foot: Footprint::Box { hx: 20.0, hy: 10.0 },
            lift: [22.0, 12.0],
            height: 30.0,
            color: Color32::GRAY,
        };
        Frame3d {
            view,
            proj,
            map,
            parts: Arc::new(vec![cap]),
        }
    }

    #[test]
    fn cap_top_maps_to_the_cap_and_plate_to_the_plate() {
        let f = frame();
        let (top, _) = f.proj.project([5.0, 2.0, 30.0]).unwrap();
        let w = f.map.to_world(f.to_flat(top).unwrap());
        assert!((w[0] - 5.0).abs() < 0.01 && (w[1] - 2.0).abs() < 0.01);
        let (floor, _) = f.proj.project([200.0, 50.0, 0.0]).unwrap();
        let w = f.map.to_world(f.to_flat(floor).unwrap());
        assert!((w[0] - 200.0).abs() < 0.01 && (w[1] - 50.0).abs() < 0.01);
    }

    #[test]
    fn a_drag_started_inside_keeps_being_mapped_outside() {
        let ctx = Context::default();
        let f = frame();
        ctx.data_mut(|d| d.insert_temp(frame_id(), f.clone()));
        let inside = f.view.center();
        let outside = pos2(-30.0, -30.0);
        let mut raw = egui::RawInput {
            events: vec![
                Event::PointerButton {
                    pos: inside,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                Event::PointerMoved(outside),
                Event::PointerButton {
                    pos: outside,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
                Event::PointerMoved(outside),
            ],
            ..Default::default()
        };
        rewrite_input(&ctx, &mut raw);
        assert_ne!(raw.events[1], Event::PointerMoved(outside));
        let Event::PointerButton { pos, .. } = raw.events[2] else {
            unreachable!()
        };
        assert_ne!(
            pos, outside,
            "the release ends the drag where it was mapped"
        );
        assert_eq!(raw.events[3], Event::PointerMoved(outside));
        forget(&ctx);
        assert!(ctx.data(|d| d.get_temp::<Frame3d>(frame_id())).is_none());
    }
}
