---
# ns4-swin
title: Single window with manager screens, duplicate finder, pack name on the OLED, 3D keys
status: completed
type: feature
priority: normal
created_at: 2026-12-03T18:40:00Z
updated_at: 2026-12-03T20:30:00Z
---

## Context
The user runs two programs (emulator and Gerenciador ND) and asked for one window with every tool inside (sketch: Tocar, Bancos, Teclado físico, Relatório). Their sound folder holds identical copies; pack programs showed no bundle name; the 3D view had flat white keys.

## Higher Goal
One program that plays, organizes the banks and builds the backup for the physical instrument.

## Acceptance Criteria
- [x] Manager screens in `nd_manager::ui`, drawn inside any `Ui`; `gerenciador-nd` keeps working
- [x] `nd-matrix-1` bar pills TOCAR / BANCOS / TECLADO / RELATÓRIO; the manager opens the emulator's backups
- [x] Relatório page: sound report and byte-identical copies moved to `_repetidos` with a list, nothing deleted
- [x] OLED title shows the bundle name for pack programs
- [x] 3D: raised white keys, pressed keys tinted and lowered
- [x] Tests in every touched module; spec `library-manager.md` sections 7 and 8, `panel-3d.md`

## Out of Scope
Fader and drawbar caps in 3D; converting other instruments' programs.

## Summary of Changes
`nd-manager`: `ui/{mod,banks,sounds,report}.rs` (from `main.rs` and `sounds_ui.rs`), `duplicates.rs`; `main.rs` is a thin window. `nord-gui`: `shell.rs`, bar pills and `--screen` in `main.rs`, `prog_pack` in `state.rs`, `pack_of` in `library/packs.rs`, `title_with_pack` in `bay_program/oled.rs`, white keys in `panel3d/keys.rs`.
