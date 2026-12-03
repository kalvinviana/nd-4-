//! 3D view of the baked panel (`docs/specs/panel-3d.md`).
//!
//! The flat baked panel (`baked_view.rs`) is drawn as usual, so every control, LED and screen
//! keeps working and sounding. Its shapes are then taken back, tessellated, and drawn again in
//! perspective: the plate on a body box, buttons and knobs as raised caps. Pointer positions are
//! mapped from the 3D picture back onto the flat panel before egui sees them
//! ([`rewrite_input`]), so clicks and drags land on the control under the pointer.

pub mod camera;
mod input;
mod keys;
mod reproject;
mod scene;

use super::baked_zoom::BakedZoom;
use super::prelude::*;
use crate::baked::BakedPanelAssets;
use camera::{Camera, Projector};
use egui::{Color32, Context, Rect, Ui};
pub use input::{forget, rewrite_input};
use input::{frame_id, hook_id, Frame3d, Hook};
use scene::{PlateMap, Raised, BODY_DEPTH, PRESSED_FRACTION};
use std::sync::Arc;

/// 3D view settings kept in the panel state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View3d {
    /// Show the 3D view instead of the flat panel.
    pub on: bool,
    pub camera: Camera,
    /// Flat zoom to give back when the 3D view is left.
    saved_zoom: Option<BakedZoom>,
}

impl View3d {
    /// Switch the 3D view on or off.
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }
}

/// Draw the panel in 3D into the remaining space of `ui`.
pub fn render_panel_3d(ui: &mut Ui, state: &mut Stage4PanelState, audio_handle: &AudioHandle) {
    let ctx = ui.ctx().clone();
    let assets = BakedPanelAssets::get_or_load(&ctx);
    let aspect = assets.layout.chassis_px.width.max(1) as f32
        / assets.layout.chassis_px.height.max(1) as f32;
    let view = ui.available_rect_before_wrap();

    // Camera input: right-drag (from the hook) orbits, Ctrl+scroll / pinch zooms.
    let orbit = ctx.data_mut(|d| {
        let h = d.get_temp_mut_or_default::<Hook>(hook_id());
        std::mem::take(&mut h.orbit)
    });
    state.panel_3d.camera.orbit(orbit.x, orbit.y);
    let zoom = ctx.input(|i| i.zoom_delta());
    if (zoom - 1.0).abs() > 1e-3 {
        state.panel_3d.camera.zoom_by(zoom);
    }

    // The flat panel is always drawn whole: the 3D camera does the zooming.
    if state.panel_3d.saved_zoom.is_none() {
        state.panel_3d.saved_zoom = Some(state.baked_zoom);
    }
    state.baked_zoom = BakedZoom::default();
    let layer = ui.layer_id();
    let start = ctx.graphics_mut(|g| g.entry(layer).next_idx());
    // Tooltips would open at the flat panel's coordinates, away from the 3D pointer: hide them.
    let delay = ctx.style().interaction.tooltip_delay;
    ctx.style_mut(|s| s.interaction.tooltip_delay = f32::INFINITY);
    super::baked_view::render_baked_panel(ui, state, audio_handle);
    ctx.style_mut(|s| s.interaction.tooltip_delay = delay);
    let plate = state.baked_zoom.plate_rect(view, aspect);
    state.baked_zoom = BakedZoom::default();
    let shapes = ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        let end = list.next_idx().0;
        let mut taken = Vec::with_capacity(end.saturating_sub(start.0));
        for i in start.0..end {
            list.mutate_shape(egui::layers::ShapeIdx(i), |cs| {
                taken.push(egui::epaint::ClippedShape {
                    clip_rect: cs.clip_rect,
                    shape: std::mem::replace(&mut cs.shape, egui::Shape::Noop),
                });
            });
        }
        taken
    });
    let prims = ctx.tessellate(shapes, ctx.pixels_per_point());

    let map = PlateMap { plate, aspect };
    let proj = Projector::new(
        &state.panel_3d.camera,
        view,
        map.half_w(),
        map.half_h(),
        BODY_DEPTH,
    );
    let mut parts = scene::raised_parts(&assets.layout, &map);
    let keys = keys::keys(&assets.layout, &map);
    let first_key = parts.len();
    let mut pressed = Vec::with_capacity(keys.len());
    for k in &keys {
        let mut part = k.part;
        let n = k.midi as usize;
        let sounding = state.midi_active_keys.get(n).copied().unwrap_or(false)
            || state.mouse_held_note == Some(k.midi)
            || state.computer_kb.is_sounding(k.midi);
        if sounding {
            // A key goes down by its own travel, never below the plate.
            part.height -= part.height.min(scene::key_travel(&assets.layout));
        }
        pressed.push(sounding);
        parts.push(part);
    }
    // A cap under a held mouse button is drawn pressed in.
    let down = ctx.input(|i| i.pointer.primary_down());
    if let Some(p) = ctx.input(|i| i.pointer.latest_pos()).filter(|_| down) {
        let w = map.to_world(p);
        for part in &mut parts[..first_key] {
            if part.hit(w) {
                part.height *= PRESSED_FRACTION;
            }
        }
    }
    let grid = reproject::Grid::new(&parts, map.half_w(), map.half_h());
    let plate_tex: Vec<_> = assets.plate_tiles.iter().map(|t| t.texture.id()).collect();
    let mut split = reproject::split(prims, &map, &plate_tex, &parts, &grid);
    let tiles: Vec<keys::Tile> = assets
        .plate_tiles
        .iter()
        .map(|t| (t.texture.id(), t.u_start, t.u_end))
        .collect();
    for (i, k) in keys.iter().enumerate() {
        let mut top = keys::plate_region(&tiles, k.region, &map);
        if pressed[i] {
            let c = if k.black {
                keys::PRESSED_BLACK
            } else {
                keys::PRESSED_WHITE
            };
            keys::tint(&mut top, c);
        }
        split.parts[first_key + i] = top;
    }

    let eye = proj.eye();
    let mut out = reproject::MeshOut::default();
    out.flat(&scene::body(&map, eye), &proj);
    out.textured(&split.base, 0.0, &proj);
    // Controls far to near, then the keys in their own order (white keys, then black keys).
    let mut order = scene::far_to_near(&parts[..first_key], &proj);
    order.extend(first_key..parts.len());
    for &i in &order {
        out.flat(&scene::walls(&parts[i], parts[i].height, eye), &proj);
        out.textured(&split.parts[i], parts[i].height, &proj);
    }
    let painter = ui.painter_at(view);
    paint_backdrop(&painter, view);
    for m in out.meshes {
        painter.add(egui::Shape::mesh(m));
    }

    let nearest_first: Vec<Raised> = order.iter().rev().map(|&i| parts[i]).collect();
    ctx.data_mut(|d| {
        d.insert_temp(
            frame_id(),
            Frame3d {
                view,
                proj,
                map,
                parts: Arc::new(nearest_first),
            },
        )
    });
}

/// Bar pills: `3D` toggles the view; when on, the camera presets follow.
pub fn bar_controls(
    ui: &mut Ui,
    view: &mut View3d,
    pill: impl Fn(&mut Ui, &str) -> egui::Response,
) {
    let label = if view.on { "2D" } else { "3D" };
    if pill(ui, label)
        .on_hover_text("3D view: right-drag turns the keyboard, Ctrl+scroll zooms")
        .clicked()
    {
        view.set_on(!view.on);
    }
    if view.on {
        for p in camera::Preset::ALL {
            if pill(ui, p.label()).clicked() {
                view.camera = Camera::preset(p);
            }
        }
    }
}

/// Leave the 3D view: forget the frame and give the flat zoom back.
pub fn leave(ctx: &Context, state: &mut Stage4PanelState) {
    forget(ctx);
    if let Some(z) = state.panel_3d.saved_zoom.take() {
        state.baked_zoom = z;
    }
}

/// Dark studio floor behind the keyboard. ASSUMED: colours chosen by eye to match the plate.
fn paint_backdrop(p: &egui::Painter, view: Rect) {
    let top = Color32::from_rgb(14, 18, 26);
    let bottom = Color32::from_rgb(34, 42, 58);
    let mut m = egui::Mesh::default();
    m.colored_vertex(view.left_top(), top);
    m.colored_vertex(view.right_top(), top);
    m.colored_vertex(view.right_bottom(), bottom);
    m.colored_vertex(view.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioHandle;
    use egui::{pos2, vec2, Event, Pos2};

    fn run_frame(
        ctx: &Context,
        state: &mut Stage4PanelState,
        audio: &AudioHandle,
        input: egui::RawInput,
    ) {
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| render_panel_3d(ui, state, audio));
        });
    }

    fn raw(events: Vec<Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 800.0))),
            events,
            ..Default::default()
        }
    }

    #[test]
    fn renders_and_maps_a_click_on_a_cap_back_to_the_flat_button() {
        let ctx = Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState {
            use_baked_plate: true,
            ..Default::default()
        };
        state.panel_3d.set_on(true);
        run_frame(&ctx, &mut state, &audio, raw(vec![]));
        let frame = ctx
            .data(|d| d.get_temp::<Frame3d>(frame_id()))
            .expect("frame stored");
        assert!(frame.parts.len() > 100);
        // Screen point of a cap top maps back onto that cap on the flat panel (the farthest
        // control, so no key stands in front of it).
        let part = *frame.parts.last().unwrap();
        let (s, _) = frame
            .proj
            .project([part.c[0], part.c[1], part.height])
            .unwrap();
        let flat = frame.to_flat(s).unwrap();
        assert!((frame.map.to_world(flat)[0] - part.c[0]).abs() < 0.5);
        // The hook rewrites a click inside the view and leaves one outside alone.
        let mut input = raw(vec![
            Event::PointerMoved(s),
            Event::PointerMoved(pos2(-5.0, -5.0)),
        ]);
        rewrite_input(&ctx, &mut input);
        assert_eq!(input.events[0], Event::PointerMoved(flat));
        assert_eq!(input.events[1], Event::PointerMoved(pos2(-5.0, -5.0)));
        // Leaving the 3D view stops the rewriting.
        leave(&ctx, &mut state);
        let mut again = raw(vec![Event::PointerMoved(s)]);
        rewrite_input(&ctx, &mut again);
        assert_eq!(again.events[0], Event::PointerMoved(s));
    }

    #[test]
    fn bar_toggles_the_view_and_picks_presets() {
        let ctx = Context::default();
        let mut v = View3d::default();
        let click = |ctx: &Context, v: &mut View3d, label: &'static str| {
            let _ = ctx.run(raw(vec![]), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    bar_controls(ui, v, |ui, l| {
                        let r = ui.button(l);
                        // Simulate the click on the wanted pill.
                        if l == label {
                            let mut r = r;
                            r.flags.insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
                            r
                        } else {
                            r
                        }
                    });
                });
            });
        };
        click(&ctx, &mut v, "3D");
        assert!(v.on);
        v.camera.yaw = 0.3;
        click(&ctx, &mut v, "TOP");
        assert_eq!(v.camera, Camera::preset(camera::Preset::Top));
        click(&ctx, &mut v, "2D");
        assert!(!v.on);
    }

    #[test]
    fn dragging_the_master_knob_in_3d_changes_the_volume() {
        let ctx = Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState {
            use_baked_plate: true,
            ..Default::default()
        };
        state.panel_3d.set_on(true);
        run_frame(&ctx, &mut state, &audio, raw(vec![]));
        let frame = ctx.data(|d| d.get_temp::<Frame3d>(frame_id())).unwrap();
        let assets = BakedPanelAssets::get_or_load(&ctx);
        let k = &assets.layout.knobs[0];
        let c = frame.map.norm_to_world(k.x + k.w * 0.5, k.y + k.h * 0.5);
        let cap = frame.parts.iter().find(|p| p.hit(c)).unwrap();
        let (s, _) = frame.proj.project([c[0], c[1], cap.height]).unwrap();
        let before = state.master_volume;
        let btn = |pressed| Event::PointerButton {
            pos: s,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let steps = [
            vec![Event::PointerMoved(s), btn(true)],
            vec![Event::PointerMoved(s - vec2(0.0, 20.0))],
            vec![Event::PointerMoved(s - vec2(0.0, 40.0))],
        ];
        for events in steps {
            let mut input = raw(events);
            rewrite_input(&ctx, &mut input);
            run_frame(&ctx, &mut state, &audio, input);
        }
        assert!(
            state.master_volume > before,
            "{} -> {}",
            before,
            state.master_volume
        );
    }

    #[test]
    fn right_drag_orbits_the_camera() {
        let ctx = Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState {
            use_baked_plate: true,
            ..Default::default()
        };
        state.panel_3d.set_on(true);
        run_frame(&ctx, &mut state, &audio, raw(vec![]));
        let yaw0 = state.panel_3d.camera.yaw;
        let mut input = raw(vec![
            Event::PointerMoved(pos2(800.0, 400.0)),
            Event::PointerButton {
                pos: pos2(800.0, 400.0),
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
            Event::PointerMoved(pos2(860.0, 400.0)),
        ]);
        rewrite_input(&ctx, &mut input);
        run_frame(&ctx, &mut state, &audio, raw(vec![]));
        assert!(state.panel_3d.camera.yaw < yaw0);
    }
}
