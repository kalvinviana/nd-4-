---
# ns4-p3dv
title: 3D view of the panel, playable and connected to sound
status: completed
type: feature
priority: normal
created_at: 2026-12-03T15:30:00Z
updated_at: 2026-12-03T17:00:00Z
---

## Context
A user asked for a 3D model of the keyboard panel with working buttons and screens, inside the emulator window and connected to sound. A browser prototype (three.js) showed the idea; the emulator already has a complete flat panel (`baked_view.rs`) with every control wired.

## Higher Goal
One window where the instrument can be seen and played in 3D, with the project's own look.

## Acceptance Criteria
- [x] 3D view inside the emulator window, toggled from the bar (`3D` / `2D`), presets Front / Side / Top
- [x] Body, raised buttons, knobs and black keys; plate, LEDs and both screens live
- [x] Clicks, drags and keys in the 3D picture reach the same controls and sound as the flat panel
- [x] Right-drag orbits, Ctrl+scroll zooms; tooltips hidden in 3D (they would open off the pointer)
- [x] `--view-3d [front|side|top]` for screenshots
- [x] Tests in every new module; spec `docs/specs/panel-3d.md`

## Out of Scope
Vendor industrial design copies; modelled white keys, faders and drawbars; GPU shaders.

## Summary of Changes
New `crates/nord-gui/src/panel/panel3d/` (`camera.rs`, `scene.rs`, `reproject.rs`, `keys.rs`, `input.rs`, `mod.rs`): the flat panel is drawn, its shapes are tessellated and re-projected in perspective, caps rise, and pointer events are mapped back to the flat panel in `raw_input_hook`. `state.rs` gets `panel_3d`; `panel/mod.rs` routes to the 3D view; `main.rs` adds the hook, the bar pills and `--view-3d`.
