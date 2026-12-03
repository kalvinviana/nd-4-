---
# ns4-sfld
title: Sound folder for the emulator and the manager, with instrument memory limits
status: completed
type: feature
priority: normal
created_at: 2026-12-03T10:10:00Z
updated_at: 2026-12-03T10:50:00Z
---

## Context
Users keep their Nord Piano / Sample Library as loose `.npno` / `.nsmp4` files sorted in folders (one user: 63 pianos, 5.1 GB; 576 samples, 3.3 GB). The emulator found sounds only inside open banks, one dropped file at a time, and the manager had no way to add sounds or show what fits the instrument.

## Higher Goal
All of a user's sounds usable in the emulator; a backup for the physical instrument built from them within its memory.

## Acceptance Criteria
- [x] `nord_core::cbin::sound_folder`: index by category, lookup by program name hash; `config.json` `sound_folder`
- [x] Emulator: Sound folder tab by category; programs load missing sounds from the folder; no false `Piano not found`
- [x] Manager: "Sons do teclado" tab with 2 GB / 1 GB meters, add from folder, remove from backup, usage per program, automatic copies from the folder
- [x] Manager refuses to save a backup over either memory, before reading sound data
- [x] Closest size / version match for program sounds (`sound_names.rs`, `find_close`), as Nord Sound Manager maps missing pianos by name
- [x] `relatorio-sons` report run on the user's folder (read-only)
- [x] Tests in every touched module; spec `library-manager.md` section 5a

## Out of Scope
Converting `.nsmp3` and other instruments' programs; verifying the memory unit on hardware.

## Summary of Changes
`nord-core`: `cbin/sound_folder.rs` (with `find_close`), `cbin/sound_names.rs`, `user_config` `sound_folder`. `nord-gui`: `library/sound_folder.rs`, Folder tab in `ui.rs`, folder fallback in `program.rs`, cached file loads in `loaders.rs`, start-up in `main.rs`. `nd-manager`: `sounds.rs`, `sounds_ui.rs`, `save.rs` preview and limit, `save_tests.rs`, plan keeps sound choices, `report.rs` + `bin/relatorio_sons.rs`.
