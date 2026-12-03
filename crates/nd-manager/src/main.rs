//! Gerenciador ND: standalone window of the offline sound library manager (Portuguese UI). The
//! screens live in `nd_manager::ui`, shared with the emulator's single window.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use eframe::egui;
use nd_manager::ui::ManagerUi;
use std::path::{Path, PathBuf};

struct App(ManagerUi);

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for p in dropped_paths(ctx) {
            self.0.open_path(&p);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.0.show(ui, None));
    }
}

/// Paths of the files dropped on the window this frame.
fn dropped_paths(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    })
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gerenciador ND")
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    let mut ui = ManagerUi::new();
    for arg in std::env::args().skip(1) {
        ui.open_path(Path::new(&arg));
    }
    eframe::run_native("Gerenciador ND", opts, Box::new(|_| Ok(Box::new(App(ui)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_dropped_files_by_default() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            assert!(dropped_paths(ctx).is_empty());
        });
    }
}
