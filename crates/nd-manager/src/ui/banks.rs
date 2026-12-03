//! The "Programas" page: library list on the left, the 8 x 8 slot grid of a bank in the centre.

use super::ManagerUi;
use crate::plan::SlotId;
use crate::{bank_letter, slot_label, BANKS, PER_BANK};
use egui::{Color32, RichText};

/// Changed slots are drawn in this colour (amber).
const CHANGED: Color32 = Color32::from_rgb(234, 179, 8);
/// Width of a slot button: eight fit beside the library panel in a 1280 px window.
const SLOT_W: f32 = 104.0;
/// Longest name shown on a slot button (the full name is in the edit field).
const SLOT_CHARS: usize = 14;
/// The selected slot (cyan).
const SELECTED: Color32 = Color32::from_rgb(34, 211, 238);

/// Text of a slot button: label and name.
fn slot_text(slot: SlotId, name: Option<&str>) -> String {
    let name = name.unwrap_or("—");
    let short: String = if name.chars().count() > SLOT_CHARS {
        name.chars().take(SLOT_CHARS - 1).chain(['…']).collect()
    } else {
        name.to_string()
    };
    format!("{}\n{short}", slot_label(slot.0, slot.1))
}

impl ManagerUi {
    pub(crate) fn library_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bibliotecas");
        let base = self.plan.as_ref().map(|p| p.base);
        for (i, lib) in self.libs.iter().enumerate() {
            let mark = if Some(i) == base { "★ " } else { "" };
            let text = format!("{mark}{} ({})", lib.label, lib.programs.len());
            ui.selectable_value(&mut self.view_lib, i, text);
        }
        if self.libs.is_empty() {
            ui.label("Nenhuma aberta. Arraste arquivos para esta janela.");
            return;
        }
        if base.is_none() {
            ui.label(RichText::new("Abra um .ns4b para ter os bancos a organizar.").small());
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            ui.text_edit_singleline(&mut self.filter);
        });
        let target = self
            .selected
            .or_else(|| self.plan.as_ref().and_then(|p| p.first_free((0, 0))));
        let lib_id = self.view_lib.min(self.libs.len() - 1);
        let filter = self.filter.to_lowercase();
        let mut place = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in &self.libs[lib_id].programs {
                if !filter.is_empty() && !p.name.to_lowercase().contains(&filter) {
                    continue;
                }
                ui.horizontal(|ui| {
                    let key = (lib_id, p.entry.clone());
                    let mut on = self.picks.contains(&key);
                    if ui
                        .checkbox(&mut on, "")
                        .on_hover_text("Incluir no pacote")
                        .changed()
                    {
                        if on {
                            self.picks.push(key);
                        } else {
                            self.picks.retain(|k| *k != key);
                        }
                    }
                    let can = self.plan.is_some() && target.is_some();
                    if ui
                        .add_enabled(can, egui::Button::new("Colocar"))
                        .on_hover_text("Colocar na posição selecionada (ou na primeira livre)")
                        .clicked()
                    {
                        place = target.map(|t| (t, p.entry.clone(), p.name.clone()));
                    }
                    let warn = if p.missing_sounds > 0 { " ⚠" } else { "" };
                    ui.label(format!("{} {}{warn}", slot_label(p.bank, p.loc), p.name))
                        .on_hover_text(sounds_tooltip(&p.sounds, p.missing_sounds));
                });
            }
        });
        if let (Some((slot, entry, name)), Some(plan)) = (place, &mut self.plan) {
            plan.place(slot, lib_id, &entry, &name);
            self.selected = Some(slot);
            self.rename = name;
        }
    }

    pub(crate) fn banks(&mut self, ui: &mut egui::Ui) {
        let Some(plan) = &mut self.plan else {
            ui.centered_and_justified(|ui| ui.label("Abra um backup .ns4b para ver os bancos."));
            return;
        };
        ui.horizontal(|ui| {
            for b in 0..BANKS {
                let text = format!("Banco {}", bank_letter(b));
                ui.selectable_value(&mut self.bank, b, text);
            }
        });
        let changed: Vec<SlotId> = plan.changes().iter().map(|(s, _)| *s).collect();
        let mut clicked = None;
        egui::Grid::new("slots").spacing([4.0, 4.0]).show(ui, |ui| {
            for loc in 0..PER_BANK {
                let slot = (self.bank, loc);
                let name = plan.get(slot).map(|s| s.name.as_str());
                let mut btn =
                    egui::Button::new(slot_text(slot, name)).min_size(egui::vec2(SLOT_W, 44.0));
                if self.selected == Some(slot) {
                    btn = btn.stroke(egui::Stroke::new(2.0_f32, SELECTED));
                } else if changed.contains(&slot) {
                    btn = btn.stroke(egui::Stroke::new(2.0_f32, CHANGED));
                }
                if ui.add(btn).clicked() {
                    clicked = Some(slot);
                }
                if loc % 8 == 7 {
                    ui.end_row();
                }
            }
        });
        if let Some(slot) = clicked {
            if let Some(from) = self.moving.take() {
                plan.swap(from, slot);
            }
            self.selected = Some(slot);
            self.rename = plan.get(slot).map(|s| s.name.clone()).unwrap_or_default();
        }
        ui.separator();
        let Some(slot) = self.selected else {
            ui.label("Clique numa posição para editar.");
            return;
        };
        ui.label(RichText::new(format!("Posição {}", slot_label(slot.0, slot.1))).strong());
        if let Some(s) = plan.get(slot).cloned() {
            ui.label(format!("Vem de: {} · {}", self.libs[s.lib].label, s.entry));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.rename);
                if ui.button("Renomear").clicked() {
                    plan.rename(slot, &self.rename);
                }
                if ui.button("Mover / trocar...").clicked() {
                    self.moving = Some(slot);
                }
                if ui.button("Apagar").clicked() {
                    plan.clear(slot);
                }
            });
            if self.moving == Some(slot) {
                ui.label(RichText::new("Clique na posição de destino.").color(SELECTED));
            }
        } else {
            ui.label(
                "Vazia. Use \"Colocar\" ao lado de um programa à esquerda para trazê-lo para cá.",
            );
        }
    }
}

fn sounds_tooltip(sounds: &[String], missing: usize) -> String {
    let mut s = if sounds.is_empty() {
        "Não usa pianos nem samples desta biblioteca.".to_string()
    } else {
        format!("Usa:\n{}", sounds.join("\n"))
    };
    if missing > 0 {
        s.push_str(&format!(
            "\n⚠ {missing} som(ns) não estão nesta biblioteca."
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_and_tooltip_texts() {
        assert_eq!(slot_text((1, 9), Some("Pad")), "B:22\nPad");
        assert_eq!(slot_text((0, 0), None), "A:11\n—");
        assert_eq!(
            slot_text((0, 1), Some("Grand Imperial Hall")),
            "A:12\nGrand Imperia…"
        );
        assert!(sounds_tooltip(&[], 2).contains("⚠ 2"));
        assert!(sounds_tooltip(&["Piano/G/A.npno".into()], 0).starts_with("Usa:"));
    }
}
