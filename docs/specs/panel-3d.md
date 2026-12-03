# 3D panel view

Status: v1 · 2026-12-03 · Code: `crates/nord-gui/src/panel/panel3d/`

## 1. Scope

A perspective view of the baked panel (`baked_view.rs`) with a body, raised buttons, knobs and
black keys. It is a second way to show the same panel: every control, LED, screen and key keeps
the behaviour and sound of the flat panel, because the flat panel is still what handles input.

Out of scope: a copy of any vendor's industrial design (the plate is the project's own Slate
Matrix look, D251), faders and drawbars as 3D parts (they stay flat and work), GPU shaders.

## 2. Frame pipeline

| Step | What | Code |
|---|---|---|
| 1 | Camera input: right-drag (from the input hook) orbits, Ctrl+scroll / pinch zooms | `mod.rs` |
| 2 | Flat zoom forced to fit (the camera does the zooming); tooltips hidden for the frame | `mod.rs` |
| 3 | `render_baked_panel` draws the flat panel as usual | `baked_view.rs` |
| 4 | Its shapes are taken back from the layer and tessellated (`Context::tessellate`) | `mod.rs` |
| 5 | Triangles go to world space; plate-texture triangles stay at `z = 0`, others whose centroid is on a cap's lift square rise with that cap | `reproject.rs` |
| 6 | Triangles with an edge over 12 world units are split in four (perspective-correct enough texture) | `reproject.rs` |
| 7 | Draw order (painter's algorithm): floor shadow and body sides, plate, then each raised part far to near: lit side walls, then its lifted triangles | `scene.rs`, `mod.rs` |
| 8 | The projection, plate rectangle and parts (nearest first) are stored for the input hook | `input.rs` |

Cost (release, 1920 x 900 view, `cargo test --release`): about 4 ms CPU per frame against
0.35 ms for the flat panel; about 138 k vertices.

## 3. World and camera

- Plate in `z = 0`, centred, `x` right, `y` towards the player, `z` up; plate width `WORLD_W = 1000`.
- Camera: `yaw` (clamped to ±1.2 rad), `pitch` from top view `0` to `1.35` rad, `zoom` 0.6 to 4.
  Distance 2.2 plate widths. Presets: Front (pitch 0.95), Side (yaw 0.42, pitch 0.9), Top (pitch 0.12).
- Projection (yawed point `(x, y, z)`): `depth = d - z cos p - y sin p`,
  `screen = centre + f (x, y cos p - z sin p) / depth`. `f` and `centre` fit the body box into
  94 % of the view width / 90 % of its height, then the zoom applies.
- Inverse at height `h`: `y = (v (d - h cos p) + h sin p) / (cos p + v sin p)`, `x = u depth`,
  with `(u, v) = (screen - centre) / f`.

## 4. Raised parts

All heights are in plate layout pixels (2632 px plate) and `ASSUMED` (chosen by eye).

| Part | Footprint | Height | Lift square |
|---|---|---|---|
| Button (97) | layout rectangle | 6 | rectangle + 4 px (the sprite is drawn 4 px larger) |
| Pot (25) / encoder (6) | disc r 14 / 13 | 15 / 12 | ±20 px |
| White key (52) | layout rectangle | 8 | none: the top shows the key's plate pixels |
| Black key (36) | layout rectangle | 8 + 11 | none: the top shows the key's plate pixels |

A cap under the held mouse button is drawn at 40 % of its height. A sounding key goes down by 3
layout pixels and its top takes the flat panel's pressed colour (`#c5e8e5` white, darker black).
Draw order: controls far to near, then all white keys, then all black keys; clicks test the
reverse order, so a black key wins over the white key under it.
Light comes from above, front-left; a face gets `0.42 + 0.58 max(0, n·l)` of its colour. Faces
turned away from the eye are culled.

## 5. Input

`eframe::App::raw_input_hook` calls `panel3d::rewrite_input` before egui sees the frame:

- Pointer positions inside the view (or anywhere during a drag that started inside) are mapped
  to the flat panel: the ray is intersected with each cap's top plane, nearest cap first, then
  with the plate. A ray that misses goes to a point far outside the window.
- Right-button drags inside the view orbit the camera (accumulated, applied next frame).
- The flat view calls `panel3d::leave`, which drops the stored frame (the hook then does
  nothing) and gives back the flat zoom.

## 6. User interface and command line

- Bar pill `3D` / `2D` toggles the view; with 3D on, `FRONT`, `SIDE`, `TOP` pick presets and
  the flat zoom pills are hidden.
- `nd-matrix-1 --view-3d [front|side|top]` opens in the 3D view (works with `--screenshot`).

## 7. Tests

`camera.rs` (project / unproject round trip, fit, clamps, presets), `scene.rs` (plate map,
caps for every control, culling, shading, sort), `reproject.rs` (split keeps area and uv,
grid, plate never lifts, mesh batching), `keys.rs` (36 keys, tile seams), `input.rs` (cap and
plate mapping, drag capture), `mod.rs` (render + click mapping, master knob drag through the
3D view changes the volume, right-drag orbit, bar pills).
