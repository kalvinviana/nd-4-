# Settings screen and window

Status: v1 · 2026-12-03 · Code: `crates/nord-gui/src/settings/`, `crates/nord-gui/src/audio/devices.rs`,
`crates/nord-core/src/user_config_audio.rs`, `crates/nord-gui/src/main.rs` (window). Decision: D277.

## 1. Window

| Mode | How | Shape |
|---|---|---|
| Framed (default) | `nd-matrix-1` | System title bar, resizable, maximizable; 1600 x 820 at start, at least 960 x 520; opaque backdrop `#0E121A` around the plate |
| Borderless | `nd-matrix-1 --borderless` | The earlier frameless transparent strip (1760 x 436) with its own drag area, minimize, close and resize handles |

## 2. Screen

The bar pill `CONFIGURAÇÕES` (`shell::Screen::Settings`, `--screen configuracoes`) shows
categories on the left (with a search box matching labels and keywords) and one page on the right.

| Category | Content |
|---|---|
| Áudio (placa de som) | Driver, output device, sample rate, buffer (new, section 3) and the live audio meter |
| MIDI e teclado do computador | MIDI input port list (`audio::midi_ports`), computer keyboard bar |
| Sons e bibliotecas | The `.ns4b` browser of the Studio Settings dialog |
| Motor de som (firmware) | Firmware option cards (`firmware_panel`), pushed to the engine at once |
| Tela e aparência | Text size (saved), 3D view on or off |
| Atualização do sistema (OS) | OS update file and wave tables (`os_update_panel`) |
| Sobre e ajuda | Version, ASIO licence note, useful command-line options |

## 3. Audio output

Saved in `config.json` key `audio` (`AudioOutput`: `driver`, `device`, `sample_rate`, `buffer`),
absent fields mean the system default; a non-positive number reads as absent.

| Step | Rule |
|---|---|
| Drivers | `cpal::available_hosts()` of the build: WASAPI on Windows; ASIO only in an ASIO build (section 4) |
| Devices | listed on a thread per driver: name, channels, the rates of 44.1 / 48 / 88.2 / 96 kHz inside the device's ranges, default rate, buffer range |
| Buffer | 64 to 2048 frames (out-of-range sizes disabled), latency `frames / rate` in ms, labelled live <= 6 ms, acceptable <= 12 ms (ASSUMED rules of thumb) |
| Open | `devices::open_output`: unknown driver, unplugged device or unsupported rate each fall back to the default with a log line; `--audio-buffer` wins over the saved buffer |
| Apply | saves, then reopens the program with the same arguments (the audio thread opens its device once) |

## 4. ASIO

cpal's `asio` feature builds `asio-sys`, which downloads Steinberg's ASIO SDK and needs MSVC and
libclang, so it is built on Windows only, by the manual workflow `.github/workflows/windows-asio.yml`
(`--features cpal/asio`, no crate feature, so `--all-features` CI runs stay ASIO-free). The SDK is
dual licensed (Steinberg's free proprietary agreement or GPLv3); this project is not GPLv3, so an
ASIO build is shared only by someone who signed Steinberg's agreement. Not legal advice
(`docs/LEGAL.md`).

## 5. Tests

`user_config_audio.rs` (round trip, lenient numbers, latency), `audio/devices.rs` (rate ranges,
unknown driver, fallback notes), `settings/audio.rs` (labels, save, draw without a sound card),
`settings/mod.rs` (search, every category draws), `shell.rs` (screens), `main.rs` (window shape,
`--borderless`, `--screen`).
