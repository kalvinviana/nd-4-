//! Manager screens (Portuguese UI), drawn inside any `egui::Ui`: the `gerenciador-nd` window and
//! the BANCOS / TECLADO pages of the emulator's single window (`nord-gui`, `docs/specs/library-manager.md`
//! section 7).
//!
//! Left: the open libraries and the programs of the selected one. Centre: the eight banks of the
//! base backup, 64 slots each (`banks.rs`), or the instrument's sounds (`sounds.rs`). Every
//! operation lives in the library modules (`plan`, `save`, `bundle`); these files draw and dispatch.

use crate::bundle::{self, Pick};
use crate::library::Library;
use crate::plan::{Plan, SlotId};
use crate::save::{self, SaveSummary};
use egui::{Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

mod banks;
mod report;
mod sounds;

/// Extensions the manager opens: the backup and every Nord bundle (same list as the emulator,
/// `nord-gui/src/file_picker.rs` `LIBRARY_EXTS`).
const OPEN_EXTS: &[&str] = &[
    "ns4b",
    "ns4pbundle",
    "ns3fb",
    "np4pbundle",
    "np5pbundle",
    "ne6pbundle",
    "ng2pbundle",
    "nw2pbundle",
];

/// A finished background job: the message to show.
type Job = Receiver<Result<String, String>>;

/// State of the manager screens.
#[derive(Default)]
pub struct ManagerUi {
    pub(crate) libs: Vec<Library>,
    pub(crate) plan: Option<Plan>,
    view_lib: usize,
    bank: u16,
    selected: Option<SlotId>,
    moving: Option<SlotId>,
    rename: String,
    filter: String,
    picks: Vec<(usize, String)>,
    status: String,
    pub(crate) error: Option<String>,
    job: Option<Job>,
    /// The sound folder (shared with the emulator through `config.json` `sound_folder`).
    pub(crate) folder: Option<nord_core::cbin::SoundFolder>,
    page: Page,
    report: report::ReportPage,
    pub(crate) sound_filter: String,
    /// Last save preview with the plan and folder it was computed for (`sounds_ui.rs`).
    pub(crate) preview_cache: Option<(Plan, Option<PathBuf>, crate::save::Preview)>,
}

/// Page of the central panel.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Programs,
    Sounds,
    /// Sound report and identical copies (`report.rs`).
    Report,
}

/// `true` when `path` has an extension the manager opens.
pub fn is_openable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPEN_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// `true` when `path` is a backup (`.ns4b`), which can serve as the base.
pub fn is_backup(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ns4b"))
}

/// Default name of the saved backup: `<base>-organizado.ns4b` next to the base.
fn suggested_save_name(base: &str) -> String {
    let stem = base.strip_suffix(".ns4b").unwrap_or(base);
    format!("{stem}-organizado.ns4b")
}

/// One line about a finished save.
fn save_message(s: &SaveSummary, dst: &Path) -> String {
    let mut msg = format!(
        "Salvo em {}: {} programa(s), {} posição(ões) apagada(s), {} piano(s)/sample(s) copiado(s) ({:.1} MB), {} removido(s). Teclado: {} de pianos, {} de samples.",
        dst.display(),
        s.programs,
        s.cleared,
        s.sounds_added.len(),
        s.sound_bytes as f64 / 1e6,
        s.sounds_removed,
        crate::sounds::gb(s.usage.piano),
        crate::sounds::gb(s.usage.sample)
    );
    if s.sounds_missing > 0 {
        msg.push_str(&format!(
            " Atenção: {} som(ns) usado(s) não estava(m) em nenhuma biblioteca aberta.",
            s.sounds_missing
        ));
    }
    msg
}

impl ManagerUi {
    /// Manager with the saved sound folder (`config.json` `sound_folder`, shared with the
    /// emulator) already indexed.
    pub fn new() -> Self {
        let mut ui = Self {
            status: "Abra um backup .ns4b como base e adicione pacotes .ns4pbundle.".into(),
            ..Default::default()
        };
        if let Some(Ok(Some(dir))) = nord_core::user_config::default_config_path()
            .as_deref()
            .map(nord_core::user_config::saved_sound_folder)
        {
            ui.open_folder(&dir, false);
        }
        ui
    }

    /// The indexed sound folder, if one is chosen.
    pub fn folder(&self) -> Option<&nord_core::cbin::SoundFolder> {
        self.folder.as_ref()
    }

    /// Draw the manager into `ui`. `page`: the page to show (the emulator's tabs pick it);
    /// `None` shows the manager's own page switch (the standalone window).
    pub fn show(&mut self, ui: &mut egui::Ui, page: Option<Page>) {
        self.poll_job(ui.ctx());
        if let Some(p) = page {
            self.page = p;
        }
        egui::TopBottomPanel::top("ndm_top").show_inside(ui, |ui| self.top_bar(ui));
        egui::SidePanel::left("ndm_libs")
            .default_width(380.0)
            .show_inside(ui, |ui| self.library_panel(ui));
        egui::CentralPanel::default().show_inside(ui, |ui| {
            if page.is_none() {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.page, Page::Programs, "Programas");
                    ui.selectable_value(&mut self.page, Page::Sounds, "Sons do teclado");
                    ui.selectable_value(&mut self.page, Page::Report, "Relatório");
                });
                ui.separator();
            }
            match self.page {
                Page::Programs => {
                    egui::ScrollArea::both().show(ui, |ui| self.banks(ui));
                }
                Page::Sounds => self.sounds_tab(ui),
                Page::Report => self.report_tab(ui),
            }
        });
    }

    /// Indexes `dir` as the sound folder; `remember` stores it for the next start (and for the
    /// emulator, which reads the same setting).
    pub fn open_folder(&mut self, dir: &Path, remember: bool) {
        match nord_core::cbin::SoundFolder::scan(dir) {
            Ok(f) => {
                self.status = format!(
                    "Pasta de sons: {} pianos e {} samples em {}.",
                    f.total(nord_core::cbin::SoundKind::Piano).0,
                    f.total(nord_core::cbin::SoundKind::Sample).0,
                    dir.display()
                );
                self.folder = Some(f);
                if remember {
                    if let Some(cfg) = nord_core::user_config::default_config_path() {
                        let saved = dir.display().to_string();
                        let _ = nord_core::user_config::update(&cfg, |c| {
                            c.sound_folder = Some(saved);
                        });
                    }
                }
            }
            Err(e) => self.error = Some(format!("Pasta de sons: {e}")),
        }
    }

    pub fn open_path(&mut self, path: &Path) {
        if !is_openable(path) {
            self.error = Some(format!("Tipo de arquivo não suportado: {}", path.display()));
            return;
        }
        if self.libs.iter().any(|l| l.path() == Some(path)) {
            self.status = "Esse arquivo já está aberto.".into();
            return;
        }
        match Library::open(path) {
            Ok(lib) => {
                let n = lib.programs.len();
                self.libs.push(lib);
                let id = self.libs.len() - 1;
                if self.plan.is_none() && is_backup(path) {
                    self.plan = Some(Plan::new(id, &self.libs[id]));
                }
                self.view_lib = id;
                self.status = format!("Aberto: {} ({n} programas).", self.libs[id].label);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Não foi possível abrir: {e}")),
        }
    }

    pub fn pick_and_open(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Backups e pacotes Nord", OPEN_EXTS)
            .add_filter("Todos os arquivos", &["*"])
            .pick_files()
        {
            for f in files {
                self.open_path(&f);
            }
        }
    }

    fn start_save(&mut self) {
        let Some(plan) = self.plan.clone() else {
            return;
        };
        let base = &self.libs[plan.base];
        let dir = base.path().and_then(Path::parent).map(Path::to_path_buf);
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Backup Nord Stage 4", &["ns4b"])
            .set_file_name(suggested_save_name(&base.label));
        if let Some(d) = dir {
            dlg = dlg.set_directory(d);
        }
        let Some(dst) = dlg.save_file() else { return };
        let libs = self.libs.clone();
        let folder = self.folder.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = save::save(&plan, &libs, folder.as_ref(), &dst).map(|s| save_message(&s, &dst));
            let _ = tx.send(r);
        });
        self.job = Some(rx);
        self.status = "Salvando o backup... (pode levar alguns minutos)".into();
    }

    fn start_export(&mut self) {
        let picks: Vec<Pick> = self
            .picks
            .iter()
            .map(|(lib, entry)| bundle::pick(*lib, entry))
            .collect();
        let Some(dst) = rfd::FileDialog::new()
            .add_filter("Pacote Nord Stage 4", &["ns4pbundle"])
            .set_file_name("Meu pacote.ns4pbundle")
            .save_file()
        else {
            return;
        };
        let libs = self.libs.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = bundle::export(&picks, &libs, &dst).map(|r| {
                format!(
                    "Pacote salvo em {}: {} programa(s), {} piano(s)/sample(s), {:.1} MB.",
                    dst.display(),
                    r.programs,
                    r.sounds,
                    r.bytes as f64 / 1e6
                )
            });
            let _ = tx.send(r);
        });
        self.job = Some(rx);
        self.status = "Exportando o pacote...".into();
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.job else { return };
        match rx.try_recv() {
            Ok(Ok(msg)) => {
                self.status = msg;
                self.error = None;
                self.job = None;
            }
            Ok(Err(e)) => {
                // Nothing was saved: the changes stay pending.
                self.error = Some(e);
                self.job = None;
            }
            Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let busy = self.job.is_some();
            if ui.button("📂 Abrir backup ou pacote...").clicked() {
                self.pick_and_open();
            }
            if ui
                .button("🎵 Pasta de sons...")
                .on_hover_text("A pasta com seus pianos (.npno) e samples (.nsmp4). Fica lembrada.")
                .clicked()
            {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.open_folder(&dir, true);
                }
            }
            let dirty = self.plan.as_ref().is_some_and(Plan::is_dirty);
            if ui
                .add_enabled(
                    dirty && !busy,
                    egui::Button::new("💾 Salvar backup como..."),
                )
                .clicked()
            {
                self.start_save();
            }
            let label = format!(
                "📦 Exportar {} programa(s) como pacote...",
                self.picks.len()
            );
            if ui
                .add_enabled(!self.picks.is_empty() && !busy, egui::Button::new(label))
                .clicked()
            {
                self.start_export();
            }
            if let Some(p) = &self.plan {
                ui.separator();
                ui.label(format!(
                    "Base: {} · {} programas · {} alteração(ões) em relação à base",
                    self.libs[p.base].label,
                    p.len(),
                    p.changes().len() + p.sounds.removed.len() + p.sounds.added.len()
                ));
            }
        });
        ui.label(RichText::new(&self.status).small());
        if let Some(e) = &self.error {
            ui.label(
                RichText::new(e)
                    .small()
                    .color(Color32::from_rgb(248, 113, 113)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_and_bundles_open_and_other_files_do_not() {
        assert!(is_openable(Path::new("Fábrica.NS4B")));
        assert!(is_openable(Path::new("Filipe.ns4pbundle")));
        assert!(is_openable(Path::new("x.ns3fb")));
        assert!(!is_openable(Path::new("x.ns4p")));
        assert!(!is_openable(Path::new("ns4b")));
        assert!(is_backup(Path::new("a.ns4b")));
        assert!(!is_backup(Path::new("a.ns4pbundle")));
    }

    #[test]
    fn texts_shown_to_the_user() {
        assert_eq!(
            suggested_save_name("Factory.ns4b"),
            "Factory-organizado.ns4b"
        );
        let s = SaveSummary {
            programs: 2,
            sounds_missing: 1,
            ..Default::default()
        };
        let m = save_message(&s, Path::new("out.ns4b"));
        assert!(m.contains("2 programa(s)") && m.contains("Atenção: 1"));
    }

    #[test]
    fn opening_a_file_twice_or_of_the_wrong_type_is_reported() {
        let mut app = ManagerUi::default();
        app.open_path(Path::new("x.txt"));
        assert!(app.error.as_deref().unwrap().contains("não suportado"));
        app.open_path(Path::new("/nao/existe.ns4b"));
        assert!(app
            .error
            .as_deref()
            .unwrap()
            .contains("Não foi possível abrir"));
        assert!(app.plan.is_none());
    }

    #[test]
    fn draws_every_page_inside_a_ui() {
        let ctx = egui::Context::default();
        let mut m = ManagerUi::default();
        for page in [
            None,
            Some(Page::Programs),
            Some(Page::Report),
            Some(Page::Sounds),
        ] {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| m.show(ui, page));
            });
        }
        assert_eq!(m.page, Page::Sounds);
    }
}
