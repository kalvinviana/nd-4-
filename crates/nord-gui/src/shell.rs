//! Single window (`docs/specs/library-manager.md` section 7): the bar's screen pills switch
//! between playing the panel and the manager screens (banks, the instrument's sounds, the
//! report). The manager is created on first use and keeps its state while the user plays.

use egui::{Color32, Response, RichText, Ui};
use nd_manager::ui::{ManagerUi, Page};
use std::path::Path;

/// Screen of the single window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The panel (2D or 3D), with sound.
    #[default]
    Play,
    /// Organize banks: place, move, rename programs; save a backup or export a bundle.
    Banks,
    /// The instrument's sounds and its memory limits.
    Keyboard,
    /// Sound report and identical copies.
    Report,
    /// Audio interface, MIDI, libraries, engine, display (`settings/`).
    Settings,
}

impl Screen {
    /// All screens, in bar order.
    pub const ALL: [Screen; 5] = [
        Screen::Play,
        Screen::Banks,
        Screen::Keyboard,
        Screen::Report,
        Screen::Settings,
    ];

    /// Bar label.
    pub fn label(self) -> &'static str {
        match self {
            Screen::Play => "TOCAR",
            Screen::Banks => "BANCOS",
            Screen::Keyboard => "TECLADO",
            Screen::Report => "RELATÓRIO",
            Screen::Settings => "CONFIGURAÇÕES",
        }
    }

    /// Hover text of the pill.
    pub fn hint(self) -> &'static str {
        match self {
            Screen::Play => "O painel, em 2D ou 3D, com som",
            Screen::Banks => "Organizar os bancos e salvar um backup para o teclado",
            Screen::Keyboard => "Os sons que vão para o teclado e a memória dele",
            Screen::Report => "Relatório da pasta de sons e cópias repetidas",
            Screen::Settings => "Placa de som, MIDI, bibliotecas, motor de som e tela",
        }
    }

    /// Manager page of this screen (`None` for the panel).
    pub fn page(self) -> Option<Page> {
        match self {
            Screen::Play => None,
            Screen::Banks => Some(Page::Programs),
            Screen::Keyboard => Some(Page::Sounds),
            Screen::Report => Some(Page::Report),
            Screen::Settings => None,
        }
    }
}

/// Screen switch and the manager state of the single window.
#[derive(Default)]
pub struct Shell {
    pub screen: Screen,
    manager: Option<ManagerUi>,
}

/// Fill of the manager screens (the panel screen is transparent around the plate).
/// ASSUMED: the dark navy of the plate rim, chosen by eye.
pub const PAGE_FILL: Color32 = Color32::from_rgb(18, 24, 36);

impl Shell {
    /// Shell opened on `screen`.
    pub fn on(screen: Screen) -> Self {
        Self {
            screen,
            manager: None,
        }
    }

    /// `true` while a manager screen is shown.
    pub fn in_manager(&self) -> bool {
        self.screen != Screen::Play
    }

    /// The manager, created on first use.
    pub fn manager(&mut self) -> &mut ManagerUi {
        self.manager.get_or_insert_with(ManagerUi::new)
    }

    /// The screen pills; the current one is drawn lit.
    pub fn bar_pills(&mut self, ui: &mut Ui, text_px: f32) {
        for s in Screen::ALL {
            if pill(ui, s.label(), s == self.screen, text_px)
                .on_hover_text(s.hint())
                .clicked()
            {
                self.screen = s;
            }
        }
    }

    /// Draw the current manager screen into `ui` (nothing on the panel screen). The first time,
    /// the manager opens `open_in_emulator`, the backups the emulator plays from, so both sides
    /// start on the same banks.
    pub fn show(&mut self, ui: &mut Ui, open_in_emulator: &[&Path]) {
        let Some(page) = self.screen.page() else {
            return;
        };
        if self.manager.is_none() {
            let m = self.manager();
            for p in open_in_emulator {
                m.open_path(p);
            }
        }
        self.manager().show(ui, Some(page));
    }

    /// Give dropped files to the manager while one of its screens is shown. Returns `false` on
    /// the panel screen, where the emulator opens them itself.
    pub fn take_dropped(&mut self, path: &Path) -> bool {
        if self.screen.page().is_none() {
            return false;
        }
        self.manager().open_path(path);
        true
    }
}

/// A bar pill like the emulator's, lit (cyan) when `on`.
fn pill(ui: &mut Ui, label: &str, on: bool, text_px: f32) -> Response {
    let (fill, text) = if on {
        (
            Color32::from_rgb(22, 132, 146),
            Color32::from_rgb(240, 252, 255),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(20, 22, 26, 200),
            Color32::from_rgb(236, 240, 244),
        )
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(text_px).strong().color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(
                0.8_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, 45),
            ))
            .corner_radius(4.0),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_have_labels_and_pages() {
        assert_eq!(
            Screen::ALL.map(Screen::label),
            ["TOCAR", "BANCOS", "TECLADO", "RELATÓRIO", "CONFIGURAÇÕES"]
        );
        assert_eq!(Screen::Settings.page(), None);
        assert_eq!(Screen::Play.page(), None);
        assert_eq!(Screen::Banks.page(), Some(Page::Programs));
        assert_eq!(Screen::Keyboard.page(), Some(Page::Sounds));
        assert_eq!(Screen::Report.page(), Some(Page::Report));
        assert!(Screen::ALL.iter().all(|s| !s.hint().is_empty()));
    }

    #[test]
    fn dropped_files_go_to_the_manager_only_on_its_screens() {
        let mut sh = Shell::on(Screen::Play);
        assert!(!sh.take_dropped(Path::new("a.ns4b")));
        assert!(sh.manager.is_none());
        sh.screen = Screen::Settings;
        assert!(!sh.take_dropped(Path::new("a.ns4b")));
        sh.screen = Screen::Banks;
        assert!(sh.take_dropped(Path::new("nao-existe.ns4b")));
        assert!(sh.manager.is_some());
    }

    #[test]
    fn draws_every_screen() {
        let ctx = egui::Context::default();
        let mut sh = Shell::default();
        for s in Screen::ALL {
            sh.screen = s;
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    sh.bar_pills(ui, 9.0);
                    sh.show(ui, &[Path::new("nao-existe.ns4b")]);
                });
            });
        }
        assert!(sh.in_manager());
    }
}
