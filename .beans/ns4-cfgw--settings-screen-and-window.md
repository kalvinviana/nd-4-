---
# ns4-cfgw
title: Framed window and CONFIGURAÇÕES screen with the audio output choice
status: completed
type: feature
priority: normal
created_at: 2026-12-03T22:40:00Z
updated_at: 2026-12-03T23:30:00Z
---

## Context
The owner asked for the program inside a normal window and for one page with every setting, including a category for the audio interface and its driver (ASIO wanted). The app was a frameless strip; audio always used the default device.

## Higher Goal
A desktop app a musician configures without the command line.

## Acceptance Criteria
- [x] Framed resizable window by default, `--borderless` keeps the old one
- [x] CONFIGURAÇÕES pill and screen with categories and search
- [x] Áudio page: driver, device, rate, buffer with latency; saved in `config.json`; applied by reopening
- [x] Audio thread opens the saved choice with fallbacks
- [x] Manual Windows workflow for an ASIO build, licence note
- [x] Tests in every new module; spec `settings.md`, D304

## Out of Scope
WASAPI exclusive mode; switching the device without a restart; testing the ASIO build (needs a Windows runner).

## Summary of Changes
`nord-core`: `user_config_audio.rs`, `UserConfig::audio`. `nord-gui`: `audio/devices.rs`, `audio/io.rs`, `settings/{mod,audio}.rs`, `shell.rs` Settings screen, `main.rs` framed window, `--borderless`, restart. `.github/workflows/windows-asio.yml`. Docs: `specs/settings.md`, D304.
