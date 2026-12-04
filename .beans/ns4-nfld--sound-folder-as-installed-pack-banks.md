---
# ns4-nfld
title: Sound folder as if installed, bundles as pack banks I..Z, no console window
status: completed
type: feature
priority: normal
created_at: 2026-12-03T16:00:00Z
updated_at: 2026-12-03T16:40:00Z
---

## Context
The user keeps the whole Nord library and the signature bundles in one folder and wants the emulator to behave as if all of it were installed on the instrument, in one window without the console.

## Higher Goal
Every sound and program of the user's folder reachable from the panel itself.

## Acceptance Criteria
- [x] No console window on Windows (`windows_subsystem`), messages in `app.log`
- [x] Folder pianos in PIANO SELECT by their header type, samples in the Synth pages by folder category, each stem once
- [x] Folder backup opens as primary when none is open; each `.ns4pbundle` becomes read-only pack banks `I`..`Z`
- [x] BANK reaches pack banks, program buttons load their programs; Store, Organize, Import, Export stay on `A`..`H`
- [x] Tests in every touched module; spec `library-manager.md` section 5a

## Out of Scope
The single-window shell of the design sketch (tools as pages); bank names on the OLED.

## Summary of Changes
`nord-core`: `SoundFolder::libraries`. `nord-gui`: `library/catalog_folder.rs`, `library/packs.rs`, loaders route folder keys, `poll.rs` sets the browsable bank count, `store.rs` `MAX_BANKS` / `active_banks`, read-only pack banks in `actions.rs`, Organize map accepts pack locations, `main.rs` start-up and window subsystem.
