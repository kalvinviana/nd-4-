//! "Áudio (placa de som)" category: driver, output device, sample rate and buffer. The choice is
//! saved in `config.json` `audio` and takes effect when the audio restarts (the app reopens
//! itself, `SettingsAction::Restart`). Device lists are read on a thread: some drivers are slow.

use crate::audio::devices::{self, DeviceInfo, BUFFERS};
use crate::audio::meter::AudioMeter;
use egui::{Color32, RichText, Ui};
use nord_core::user_config_audio::{buffer_ms, AudioOutput};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};

/// Latency colours of the buffer readout: playable live, acceptable, noticeable.
/// ASSUMED: the usual 6 ms / 12 ms rules of thumb for live keyboards.
const LIVE_MS: f32 = 6.0;
const OK_MS: f32 = 12.0;

/// State of the audio category.
#[derive(Default)]
pub struct AudioPanel {
    /// The choice being edited.
    pub edit: AudioOutput,
    /// What `config.json` holds (to show "not applied yet").
    saved: AudioOutput,
    loaded: bool,
    drivers: Vec<String>,
    devices: Option<Result<Vec<DeviceInfo>, String>>,
    scan: Option<Receiver<Result<Vec<DeviceInfo>, String>>>,
    pub note: String,
}

/// Words for a latency in ms.
pub fn latency_label(ms: f32) -> (&'static str, Color32) {
    if ms <= LIVE_MS {
        ("bom para tocar ao vivo", Color32::from_rgb(34, 197, 94))
    } else if ms <= OK_MS {
        ("aceitável", Color32::from_rgb(234, 179, 8))
    } else {
        ("atraso perceptível", Color32::from_rgb(239, 68, 68))
    }
}

impl AudioPanel {
    fn load(&mut self, config: Option<&Path>) {
        let cfg = config
            .map(nord_core::user_config::load_or_default)
            .unwrap_or_default();
        self.saved = cfg.audio.clone();
        self.edit = cfg.audio;
        self.drivers = devices::driver_names();
        self.loaded = true;
        self.rescan();
    }

    /// Read the device list of the edited driver again.
    pub fn rescan(&mut self) {
        let driver = self.edit.driver.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(devices::list_devices(driver.as_deref()));
        });
        self.scan = Some(rx);
        self.devices = None;
    }

    fn poll(&mut self, ui: &Ui) {
        let Some(rx) = &self.scan else { return };
        match rx.try_recv() {
            Ok(r) => {
                self.devices = Some(r);
                self.scan = None;
            }
            Err(_) => ui
                .ctx()
                .request_repaint_after(std::time::Duration::from_millis(150)),
        }
    }

    /// `true` when the edited choice differs from the saved one.
    pub fn dirty(&self) -> bool {
        self.edit != self.saved
    }

    /// Save the edited choice; returns `true` when it was written.
    pub fn save(&mut self, config: Option<&Path>) -> bool {
        let Some(path) = config else {
            self.note = "Sem pasta de configuração: não foi possível salvar.".into();
            return false;
        };
        let audio = self.edit.clone();
        match nord_core::user_config::update(path, |c| c.audio = audio) {
            Ok(()) => {
                self.saved = self.edit.clone();
                true
            }
            Err(e) => {
                self.note = format!("Erro ao salvar: {e}");
                false
            }
        }
    }

    /// Draw the category. Returns `true` when the user asks to apply (save and restart audio).
    pub fn show(&mut self, ui: &mut Ui, config: Option<&Path>, meter: &AudioMeter) -> bool {
        if !self.loaded {
            self.load(config);
        }
        self.poll(ui);
        let mut apply = false;
        ui.label(
            RichText::new(
                "Por onde o som sai e com quanto atraso. Buffer menor = menos atraso, mas exige mais do computador.",
            )
            .weak(),
        );
        ui.add_space(8.0);

        ui.group(|ui| {
            ui.label(RichText::new("Driver").strong());
            let current = self
                .edit
                .driver
                .clone()
                .unwrap_or_else(devices::default_driver);
            ui.horizontal_wrapped(|ui| {
                for d in self.drivers.clone() {
                    if ui.selectable_label(current == d, &d).clicked() && current != d {
                        self.edit.driver = Some(d);
                        self.edit.device = None;
                        self.rescan();
                    }
                }
            });
            if !self.drivers.iter().any(|d| d.eq_ignore_ascii_case("ASIO")) {
                ui.label(
                    RichText::new(
                        "ASIO não está nesta versão do programa: ela precisa ser compilada com o kit ASIO (veja Sobre e ajuda).",
                    )
                    .small()
                    .weak(),
                );
            }
        });
        ui.add_space(6.0);

        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Dispositivo de saída").strong());
                if ui.small_button("Procurar de novo").clicked() {
                    self.rescan();
                }
            });
            let devices = self.devices.clone();
            match &devices {
                None => {
                    ui.spinner();
                }
                Some(Err(e)) => {
                    ui.colored_label(Color32::from_rgb(248, 113, 113), e);
                }
                Some(Ok(list)) => {
                    let label = self
                        .edit
                        .device
                        .clone()
                        .unwrap_or_else(|| "Padrão do sistema".into());
                    egui::ComboBox::from_id_salt("audio_device")
                        .selected_text(label)
                        .width(420.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.edit.device, None, "Padrão do sistema");
                            for d in list {
                                ui.selectable_value(
                                    &mut self.edit.device,
                                    Some(d.name.clone()),
                                    format!("{} · {} canais", d.name, d.channels),
                                );
                            }
                        });
                    let info = self
                        .edit
                        .device
                        .as_ref()
                        .and_then(|n| list.iter().find(|d| &d.name == n))
                        .cloned();
                    self.rate_and_buffer(ui, info.as_ref());
                }
            }
        });
        ui.add_space(6.0);

        ui.group(|ui| {
            ui.label(RichText::new("Saúde do áudio (agora)").strong());
            crate::audio::meter_ui::show(ui, meter);
        });
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.dirty(),
                    egui::Button::new("Aplicar e reiniciar o áudio"),
                )
                .on_hover_text("Salva e reabre o programa com a nova saída de áudio.")
                .clicked()
                && self.save(config)
            {
                apply = true;
            }
            if ui.button("Restaurar padrão").clicked() {
                self.edit = AudioOutput::default();
                self.rescan();
            }
            if self.dirty() {
                ui.label(RichText::new("Alterações ainda não aplicadas.").italics());
            }
        });
        if !self.note.is_empty() {
            ui.label(&self.note);
        }
        apply
    }

    fn rate_and_buffer(&mut self, ui: &mut Ui, info: Option<&DeviceInfo>) {
        let rates: Vec<u32> = info
            .map(|d| d.rates.clone())
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| devices::RATES.to_vec());
        let default_rate = info.map_or(48_000, |d| d.default_rate);
        ui.horizontal_wrapped(|ui| {
            ui.label("Taxa de amostragem:");
            if ui
                .selectable_label(self.edit.sample_rate.is_none(), "Padrão")
                .clicked()
            {
                self.edit.sample_rate = None;
            }
            for r in rates {
                let on = self.edit.sample_rate == Some(r);
                if ui
                    .selectable_label(on, format!("{:.1} kHz", r as f32 / 1000.0))
                    .clicked()
                {
                    self.edit.sample_rate = Some(r);
                }
            }
        });
        let range = info.and_then(|d| d.buffer);
        ui.horizontal_wrapped(|ui| {
            ui.label("Buffer:");
            if ui
                .selectable_label(self.edit.buffer.is_none(), "Automático")
                .clicked()
            {
                self.edit.buffer = None;
            }
            for b in BUFFERS {
                let fits = range.is_none_or(|(lo, hi)| lo <= b && b <= hi);
                let on = self.edit.buffer == Some(b);
                if ui
                    .add_enabled(fits, egui::SelectableLabel::new(on, b.to_string()))
                    .clicked()
                {
                    self.edit.buffer = Some(b);
                }
            }
        });
        if let Some(b) = self.edit.buffer {
            let rate = self.edit.sample_rate.unwrap_or(default_rate);
            let ms = buffer_ms(b, rate);
            let (words, color) = latency_label(ms);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{ms:.1} ms")).size(20.0).strong());
                ui.colored_label(color, words);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_words_follow_the_thresholds() {
        assert_eq!(latency_label(5.3).0, "bom para tocar ao vivo");
        assert_eq!(latency_label(10.7).0, "aceitável");
        assert_eq!(latency_label(21.3).0, "atraso perceptível");
    }

    #[test]
    fn saving_writes_the_choice_and_clears_dirty() {
        let dir = std::env::temp_dir().join(format!("nd-settings-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.json");
        let mut p = AudioPanel::default();
        p.edit.buffer = Some(256);
        assert!(p.dirty());
        assert!(p.save(Some(&cfg)));
        assert!(!p.dirty());
        let back = nord_core::user_config::load(&cfg).unwrap();
        assert_eq!(back.audio.buffer, Some(256));
        assert!(!AudioPanel::default().save(None));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn draws_without_a_sound_card() {
        let ctx = egui::Context::default();
        let meter = AudioMeter::default();
        let mut p = AudioPanel::default();
        for _ in 0..2 {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(!p.show(ui, None, &meter));
                });
            });
        }
        assert!(p.loaded);
    }
}
