//! The "Relatório" page: the sound report of the folder (`report.rs`) and the identical copies
//! that can be moved to `_repetidos` (`duplicates.rs`). Long work runs on a thread.

use super::ManagerUi;
use crate::duplicates::{self, DupGroup, DUP_DIR};
use egui::RichText;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// Answer of a background job of this page.
pub(crate) enum Done {
    Report(Result<String, String>),
    Dups(Result<Vec<DupGroup>, String>),
    Moved(Result<duplicates::Moved, String>),
}

/// State of the page.
#[derive(Default)]
pub(crate) struct ReportPage {
    text: Option<String>,
    dups: Option<Vec<DupGroup>>,
    job: Option<Receiver<Done>>,
    note: String,
}

/// One-line summary of a duplicate search.
pub fn dups_summary(groups: &[DupGroup]) -> String {
    let files: usize = groups.iter().map(|g| g.copies.len()).sum();
    let bytes: u64 = groups.iter().map(DupGroup::extra_bytes).sum();
    if files == 0 {
        return "Nenhuma cópia idêntica encontrada.".into();
    }
    format!(
        "{files} cópia(s) idêntica(s) em {} grupo(s), {:.2} GB a liberar.",
        groups.len(),
        bytes as f64 / 1e9
    )
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

fn spawn(f: impl FnOnce() -> Done + Send + 'static) -> Receiver<Done> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx
}

impl ManagerUi {
    fn poll_report(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.report.job else { return };
        let Ok(done) = rx.try_recv() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            return;
        };
        self.report.job = None;
        match done {
            Done::Report(Ok(t)) => {
                self.report.note = "Relatório pronto.".into();
                self.report.text = Some(t);
            }
            Done::Dups(Ok(g)) => {
                self.report.note = dups_summary(&g);
                self.report.dups = Some(g);
            }
            Done::Moved(Ok(m)) => {
                self.report.note = format!(
                    "{} arquivo(s) movido(s) para {DUP_DIR} ({:.2} GB). Lista em {}.",
                    m.files,
                    m.bytes as f64 / 1e9,
                    m.note.display()
                );
                self.report.dups = None;
                if let Some(root) = self.folder.as_ref().map(|f| f.root.clone()) {
                    self.open_folder(&root, false);
                }
            }
            Done::Report(Err(e)) | Done::Dups(Err(e)) | Done::Moved(Err(e)) => {
                self.report.note = format!("Erro: {e}");
            }
        }
    }

    pub(crate) fn report_tab(&mut self, ui: &mut egui::Ui) {
        self.poll_report(ui.ctx());
        let Some(root) = self.folder.as_ref().map(|f| f.root.clone()) else {
            ui.label(
                "Escolha a pasta de sons (\"Pasta de sons...\" no alto) para gerar o relatório.",
            );
            return;
        };
        let busy = self.report.job.is_some();
        ui.label(format!("Pasta: {}", root.display()));
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new("📋 Gerar relatório dos sons"))
                .on_hover_text("Para cada programa dos backups e pacotes da pasta: onde está cada piano e sample que ele usa. Não muda nada.")
                .clicked()
            {
                let r = root.clone();
                self.report.job = Some(spawn(move || Done::Report(crate::report::run(&r, |_| {}))));
                self.report.note = "Lendo os backups e pacotes...".into();
            }
            if ui
                .add_enabled(!busy, egui::Button::new("🔍 Procurar cópias repetidas"))
                .on_hover_text("Compara byte a byte. Não muda nada até você confirmar.")
                .clicked()
            {
                let r = root.clone();
                self.report.job = Some(spawn(move || {
                    Done::Dups(duplicates::find(&r, |_| {}).map_err(|e| e.to_string()))
                }));
                self.report.note = "Comparando arquivos...".into();
            }
        });
        if busy {
            ui.spinner();
        }
        ui.label(RichText::new(&self.report.note).strong());
        ui.separator();
        if let Some(groups) = self.report.dups.clone().filter(|g| !g.is_empty()) {
            self.dups_list(ui, &root, &groups, busy);
            ui.separator();
        }
        if let Some(text) = &self.report.text {
            if ui.button("💾 Salvar relatório como texto").clicked() {
                let dst = root.join("relatorio-sons.txt");
                self.report.note = match std::fs::write(&dst, text) {
                    Ok(()) => format!("Salvo em {}.", dst.display()),
                    Err(e) => format!("Erro ao salvar: {e}"),
                };
            }
            egui::ScrollArea::vertical()
                .id_salt("report_text")
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
                });
        }
    }

    fn dups_list(&mut self, ui: &mut egui::Ui, root: &Path, groups: &[DupGroup], busy: bool) {
        let label = format!("📦 Mover as cópias para \"{DUP_DIR}\" (nada é apagado)");
        if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
            let (r, g): (PathBuf, Vec<DupGroup>) = (root.to_path_buf(), groups.to_vec());
            self.report.job = Some(spawn(move || {
                Done::Moved(duplicates::move_copies(&r, &g).map_err(|e| e.to_string()))
            }));
            self.report.note = "Movendo...".into();
        }
        egui::ScrollArea::vertical()
            .id_salt("dups")
            .max_height(260.0)
            .show(ui, |ui| {
                for g in groups {
                    ui.label(format!(
                        "Fica: {}  ({:.0} MB)",
                        rel(root, &g.keep),
                        g.size as f64 / 1e6
                    ));
                    for c in &g.copies {
                        ui.label(RichText::new(format!("   → sai: {}", rel(root, c))).weak());
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_files_and_space() {
        assert_eq!(dups_summary(&[]), "Nenhuma cópia idêntica encontrada.");
        let g = DupGroup {
            keep: "a".into(),
            copies: vec!["b".into(), "c".into()],
            size: 500_000_000,
        };
        assert_eq!(
            dups_summary(&[g]),
            "2 cópia(s) idêntica(s) em 1 grupo(s), 1.00 GB a liberar."
        );
        assert_eq!(rel(Path::new("/r"), Path::new("/r/x/y.npno")), "x/y.npno");
    }

    #[test]
    fn background_jobs_report_back() {
        let rx = spawn(|| Done::Report(Ok("ok".into())));
        let mut m = ManagerUi::default();
        m.report.job = Some(rx);
        std::thread::sleep(std::time::Duration::from_millis(50));
        m.poll_report(&egui::Context::default());
        assert_eq!(m.report.text.as_deref(), Some("ok"));
        assert!(m.report.job.is_none());
    }
}
