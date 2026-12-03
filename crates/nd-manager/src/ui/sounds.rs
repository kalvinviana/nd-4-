//! The "Sons do teclado" tab: memory meters of the instrument and the two lists, the sounds the
//! saved backup will hold and the sound folder to add from. Logic lives in `sounds.rs` and
//! `save::preview`; this file draws.

use super::ManagerUi as App;
use crate::library::stem;
use crate::save::Preview;
use crate::sounds::{gb, kind_of_entry, memory_of};
use egui::{Color32, ProgressBar, RichText};
use nord_core::cbin::SoundKind;
use std::collections::HashMap;

/// Red for a memory over its limit.
const OVER: Color32 = Color32::from_rgb(220, 38, 38);
/// Green for a memory that fits.
const FITS: Color32 = Color32::from_rgb(22, 163, 74);

/// Text of a memory meter.
pub fn meter_text(kind: SoundKind, used: u64) -> String {
    let name = match kind {
        SoundKind::Piano => "Pianos",
        SoundKind::Sample => "Samples",
    };
    format!("{name}: {} de {}", gb(used), gb(memory_of(kind)))
}

/// Number of programs in the banks that use each sound, by lower-case file stem.
pub fn used_by(app: &App) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    let Some(plan) = &app.plan else { return out };
    for (_, slot) in plan.slots() {
        if let Some(p) = app.libs.get(slot.lib).and_then(|l| l.program(&slot.entry)) {
            for s in &p.sounds {
                *out.entry(stem(s).to_lowercase()).or_insert(0) += 1;
            }
        }
    }
    out
}

impl App {
    /// The save preview, recomputed only when the plan or the folder changed.
    pub(crate) fn preview(&mut self) -> Option<&Preview> {
        let plan = self.plan.as_ref()?;
        let root = self.folder.as_ref().map(|f| f.root.clone());
        let stale = self
            .preview_cache
            .as_ref()
            .is_none_or(|(p, r, _)| p != plan || *r != root);
        if stale {
            match crate::save::preview(plan, &self.libs, self.folder.as_ref()) {
                Ok(pv) => self.preview_cache = Some((plan.clone(), root, pv)),
                Err(e) => {
                    self.error = Some(e);
                    self.preview_cache = None;
                }
            }
        }
        self.preview_cache.as_ref().map(|(_, _, pv)| pv)
    }

    pub(crate) fn sounds_tab(&mut self, ui: &mut egui::Ui) {
        let Some(pv) = self.preview().cloned() else {
            ui.label("Abra um backup .ns4b para ver os sons do teclado.");
            return;
        };
        for kind in [SoundKind::Piano, SoundKind::Sample] {
            let used = pv.usage.of(kind);
            let frac = used as f32 / memory_of(kind) as f32;
            ui.add(
                ProgressBar::new(frac.min(1.0))
                    .text(meter_text(kind, used))
                    .fill(if frac > 1.0 { OVER } else { FITS }),
            );
        }
        if let Some(msg) = pv.usage.over_limit() {
            ui.label(RichText::new(msg).color(OVER));
        }
        if pv.missing > 0 {
            ui.label(format!(
                "⚠ {} som(ns) usado(s) por programas colocados não está(ão) em nenhuma biblioteca nem na pasta.",
                pv.missing
            ));
        }
        ui.separator();
        let used = used_by(self);
        ui.columns(2, |cols| {
            self.instrument_list(&mut cols[0], &pv, &used);
            self.folder_list(&mut cols[1]);
        });
    }

    fn instrument_list(&mut self, ui: &mut egui::Ui, pv: &Preview, used: &HashMap<String, usize>) {
        ui.heading("No teclado");
        let Some(plan) = &mut self.plan else { return };
        let base = &self.libs[plan.base];
        let mut rows: Vec<(SoundKind, String, u64)> = base
            .archive
            .entries()
            .iter()
            .filter_map(|e| Some((kind_of_entry(&e.name)?, e.name.clone(), e.uncompressed_size)))
            .collect();
        rows.sort_by(|a, b| {
            (a.0, stem(&a.1).to_lowercase()).cmp(&(b.0, stem(&b.1).to_lowercase()))
        });
        let mut toggle = None;
        let mut drop_added = None;
        egui::ScrollArea::vertical().id_salt("inst").show(ui, |ui| {
            for (kind, entry, size) in &rows {
                let removed = plan.sounds.removed.contains(entry);
                let n = used.get(&stem(entry).to_lowercase()).copied().unwrap_or(0);
                ui.horizontal(|ui| {
                    let label = if removed { "Recolocar" } else { "Remover" };
                    if ui.small_button(label).clicked() {
                        toggle = Some(entry.clone());
                    }
                    let mut text = RichText::new(format!(
                        "{} {}  ({:.0} MB){}",
                        icon(*kind),
                        stem(entry),
                        *size as f64 / 1e6,
                        if n > 0 {
                            format!(" · usado por {n}")
                        } else {
                            String::new()
                        }
                    ));
                    if removed {
                        text = text.strikethrough().weak();
                    } else if n == 0 {
                        text = text.weak();
                    }
                    ui.label(text);
                });
            }
            for (dest, path) in &plan.sounds.added {
                ui.horizontal(|ui| {
                    if ui.small_button("Remover").clicked() {
                        drop_added = Some(dest.clone());
                    }
                    let size = std::fs::metadata(path).map_or(0, |m| m.len());
                    let kind = kind_of_entry(dest).unwrap_or(SoundKind::Sample);
                    ui.label(format!(
                        "{} {}  ({:.0} MB) · da pasta",
                        icon(kind),
                        stem(dest),
                        size as f64 / 1e6
                    ));
                });
            }
            for a in &pv.auto {
                let kind = kind_of_entry(&a.dest).unwrap_or(SoundKind::Sample);
                ui.label(
                    RichText::new(format!(
                        "{} {}  ({:.0} MB) · automático (programa colocado)",
                        icon(kind),
                        stem(&a.dest),
                        a.size as f64 / 1e6
                    ))
                    .italics(),
                );
            }
        });
        if let Some(e) = toggle {
            if !plan.sounds.removed.remove(&e) {
                plan.sounds.removed.insert(e);
            }
        }
        if let Some(d) = drop_added {
            plan.sounds.added.remove(&d);
        }
    }

    fn folder_list(&mut self, ui: &mut egui::Ui) {
        ui.heading("Pasta de sons");
        let Some(folder) = &self.folder else {
            ui.label("Nenhuma pasta escolhida. Use \"Pasta de sons...\" no alto.");
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            ui.text_edit_singleline(&mut self.sound_filter);
        });
        let q = self.sound_filter.to_lowercase();
        let Some(plan) = &mut self.plan else { return };
        let base = &self.libs[plan.base];
        let mut add = None;
        egui::ScrollArea::vertical()
            .id_salt("folder")
            .show(ui, |ui| {
                for kind in [SoundKind::Piano, SoundKind::Sample] {
                    for (cat, sounds) in folder.by_category(kind) {
                        let shown: Vec<_> = sounds
                            .into_iter()
                            .filter(|s| q.is_empty() || s.stem.to_lowercase().contains(&q))
                            .collect();
                        if shown.is_empty() {
                            continue;
                        }
                        egui::CollapsingHeader::new(format!(
                            "{} {cat} ({})",
                            icon(kind),
                            shown.len()
                        ))
                        .id_salt((kind, &cat))
                        .default_open(!q.is_empty())
                        .show(ui, |ui| {
                            for s in shown {
                                ui.horizontal(|ui| {
                                    let have = plan.sounds.has_stem(base, &s.stem);
                                    let btn = egui::Button::new(if have {
                                        "No teclado"
                                    } else {
                                        "Adicionar"
                                    });
                                    if ui.add_enabled(!have, btn).clicked() {
                                        add = Some((kind, s.category.clone(), s.path.clone()));
                                    }
                                    ui.label(format!(
                                        "{}  ({:.0} MB)",
                                        s.stem,
                                        s.size as f64 / 1e6
                                    ));
                                });
                            }
                        });
                    }
                }
            });
        if let Some((kind, cat, path)) = add {
            plan.sounds.add(kind, &cat, path);
        }
    }
}

fn icon(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Piano => "🎹",
        SoundKind::Sample => "🎻",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meters_read_in_the_limit_units() {
        assert_eq!(
            meter_text(SoundKind::Piano, 0),
            "Pianos: 0.00 GB de 2.00 GB"
        );
        assert_eq!(
            meter_text(SoundKind::Sample, 3 * 1024 * 1024 * 1024 / 2),
            "Samples: 1.50 GB de 1.00 GB"
        );
        assert_eq!(icon(SoundKind::Piano), "🎹");
        assert!(used_by(&App::default()).is_empty());
        let _ = gb(0);
    }
}
