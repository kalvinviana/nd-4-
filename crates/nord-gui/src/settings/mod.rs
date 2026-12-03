//! "Configurações" screen of the single window (`docs/specs/settings.md`): categories on the
//! left, one page on the right. Áudio is new (`audio.rs`); the other categories reuse the panels
//! of the Studio Settings dialog (MIDI, library, firmware options, OS update) in one place.

pub mod audio;

use crate::audio::AudioHandle;
use crate::firmware_panel::FirmwarePanelState;
use crate::library::BackupLibraryState;
use crate::os_update_panel::OsUpdatePanel;
use crate::panel::Stage4PanelState;
use crate::text_scale::TextScale;
use egui::{RichText, Ui};
use std::path::Path;

/// Category of the settings screen.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    #[default]
    Audio,
    Midi,
    Libraries,
    Engine,
    Display,
    OsUpdate,
    About,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Audio,
        Category::Midi,
        Category::Libraries,
        Category::Engine,
        Category::Display,
        Category::OsUpdate,
        Category::About,
    ];

    /// Label in the category list.
    pub fn label(self) -> &'static str {
        match self {
            Category::Audio => "Áudio (placa de som)",
            Category::Midi => "MIDI e teclado do computador",
            Category::Libraries => "Sons e bibliotecas",
            Category::Engine => "Motor de som (firmware)",
            Category::Display => "Tela e aparência",
            Category::OsUpdate => "Atualização do sistema (OS)",
            Category::About => "Sobre e ajuda",
        }
    }

    /// Words a search matches besides the label.
    fn keywords(self) -> &'static str {
        match self {
            Category::Audio => {
                "driver asio wasapi placa saída buffer latência atraso dispositivo frequência"
            }
            Category::Midi => "midi entrada controlador pedal velocidade teclado computador",
            Category::Libraries => "backup ns4b pacote bundle banco programa piano sample pasta",
            Category::Engine => "firmware dsp efeitos reverb sintetizador órgão",
            Category::Display => "texto tamanho fonte zoom 3d janela",
            Category::OsUpdate => "atualização os wave tabelas arquivo",
            Category::About => "versão ajuda guia asio licença",
        }
    }

    /// `true` when `query` (lower case) finds this category.
    pub fn matches(self, query: &str) -> bool {
        query.is_empty()
            || self.label().to_lowercase().contains(query)
            || self.keywords().contains(query)
    }
}

/// What the screen asks the window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    /// Reopen the program so the new audio output takes effect.
    Restart,
    /// The firmware options changed (the window title shows them).
    FirmwareChanged,
    /// The text size changed (save it).
    TextScaleChanged,
}

/// Everything the categories edit, borrowed from the window.
pub struct SettingsCtx<'a> {
    pub state: &'a mut Stage4PanelState,
    pub library: &'a mut BackupLibraryState,
    pub firmware: &'a mut FirmwarePanelState,
    pub os_update: &'a mut OsUpdatePanel,
    pub audio: &'a AudioHandle,
    pub text_scale: &'a mut TextScale,
    pub config: Option<&'a Path>,
}

/// State of the settings screen.
#[derive(Default)]
pub struct SettingsPage {
    pub category: Category,
    search: String,
    pub audio: audio::AudioPanel,
}

impl SettingsPage {
    /// Draw the screen. Returns the actions the window must carry out.
    pub fn show(&mut self, ui: &mut Ui, cx: SettingsCtx<'_>) -> Vec<SettingsAction> {
        let mut out = Vec::new();
        egui::SidePanel::left("settings_nav")
            .default_width(260.0)
            .resizable(false)
            .show_inside(ui, |ui| {
                ui.add_space(8.0);
                ui.label("Buscar configuração");
                ui.text_edit_singleline(&mut self.search);
                ui.add_space(8.0);
                let q = self.search.trim().to_lowercase();
                for c in Category::ALL.into_iter().filter(|c| c.matches(&q)) {
                    let text = RichText::new(c.label()).size(15.0);
                    if ui.selectable_label(self.category == c, text).clicked() {
                        self.category = c;
                    }
                }
                ui.add_space(12.0);
                ui.label(
                    RichText::new("As escolhas ficam salvas para a próxima vez.")
                        .small()
                        .weak(),
                );
            });
        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.heading(self.category.label());
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.body(ui, cx, &mut out));
        });
        out
    }

    fn body(&mut self, ui: &mut Ui, cx: SettingsCtx<'_>, out: &mut Vec<SettingsAction>) {
        match self.category {
            Category::Audio => {
                if self.audio.show(ui, cx.config, cx.audio.meter()) {
                    out.push(SettingsAction::Restart);
                }
            }
            Category::Midi => {
                ui.label(RichText::new("Entrada MIDI").strong());
                match cx.audio.midi_ports() {
                    Some(ports) => crate::audio::midi_ports::show(ui, ports),
                    None => {
                        ui.label("MIDI indisponível nesta sessão.");
                    }
                }
                ui.add_space(12.0);
                ui.label(RichText::new("Teclado do computador").strong());
                crate::panel::computer_kb_bar::show_bar(ui, &mut cx.state.computer_kb);
            }
            Category::Libraries => {
                cx.library.render_browser_inline(ui, cx.state, cx.audio);
            }
            Category::Engine => {
                if cx.firmware.show_organized(ui, cx.audio) {
                    out.push(SettingsAction::FirmwareChanged);
                }
            }
            Category::Display => {
                ui.label("Tamanho do texto e dos painéis:");
                if crate::text_scale::bar_controls(ui, cx.text_scale) {
                    out.push(SettingsAction::TextScaleChanged);
                }
                ui.add_space(8.0);
                ui.checkbox(&mut cx.state.panel_3d.on, "Mostrar o painel em 3D");
            }
            Category::OsUpdate => {
                let ctx = ui.ctx().clone();
                cx.os_update.show_inline(&ctx, ui);
            }
            Category::About => about(ui),
        }
    }
}

fn about(ui: &mut Ui) {
    ui.label(format!(
        "{} {}",
        crate::branding::PRODUCT_NAME,
        env!("CARGO_PKG_VERSION")
    ));
    ui.add_space(8.0);
    ui.label(RichText::new("ASIO").strong());
    ui.label(
        "O driver ASIO só aparece numa versão do programa compilada com o kit ASIO da Steinberg \
         (opção `asio`). O kit tem duas licenças: uma gratuita da Steinberg, assinada por quem \
         distribui o programa, ou a GPLv3, que exige distribuir o programa inteiro como GPLv3. \
         Para uso próprio, compilar no seu computador não é distribuição.",
    );
    ui.add_space(8.0);
    ui.label("Opções de linha de comando úteis: --borderless (janela antiga sem moldura), --screen, --view-3d, --audio-buffer.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_have_labels_and_search_finds_them() {
        assert!(Category::ALL.iter().all(|c| !c.label().is_empty()));
        assert!(Category::Audio.matches("asio"));
        assert!(Category::Audio.matches("placa"));
        assert!(Category::Midi.matches("pedal"));
        assert!(!Category::Midi.matches("asio"));
        assert!(Category::About.matches(""));
    }

    #[test]
    fn every_category_draws() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut library = BackupLibraryState::new();
        let mut firmware = FirmwarePanelState::new(Default::default());
        let mut os = OsUpdatePanel::with_args(None, None, &[]);
        let mut scale = TextScale::default();
        let mut page = SettingsPage::default();
        for c in Category::ALL {
            page.category = c;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let acts = page.show(
                        ui,
                        SettingsCtx {
                            state: &mut state,
                            library: &mut library,
                            firmware: &mut firmware,
                            os_update: &mut os,
                            audio: &audio,
                            text_scale: &mut scale,
                            config: None,
                        },
                    );
                    assert!(acts.is_empty());
                });
            });
        }
    }
}
