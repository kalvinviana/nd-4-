//! The user's sound folder in the library drawer: loose `.npno` / `.nsmp4` files on disk
//! (`nord_core::cbin::sound_folder`), listed by category in the "Sound folder" tab and used as a
//! fallback when a program names a piano or sample no open bank holds. The folder is remembered
//! in `config.json` (`sound_folder`) and indexed again at start-up.

use super::BackupLibraryState;
use nord_core::cbin::{ProgramDecoded, ProgramSoundRefs, SoundFolder, SoundKind};
use nord_core::synth::SynthOscMode;
use std::path::{Path, PathBuf};

/// Folder files standing in for the sounds a program's banks lack (`None` where a bank had it,
/// the layer is off-hash, or the folder lacks it too).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderRefs {
    pub piano_a: Option<PathBuf>,
    pub piano_b: Option<PathBuf>,
    pub synth: [Option<PathBuf>; 3],
}

impl FolderRefs {
    /// Number of sounds the folder supplies.
    pub fn count(&self) -> usize {
        [&self.piano_a, &self.piano_b]
            .into_iter()
            .chain(self.synth.iter())
            .filter(|p| p.is_some())
            .count()
    }

    /// `refs` with each folder hit filled in as its path, so the `Piano not found` / `Sample not
    /// found` check counts folder sounds as present.
    pub fn fill(&self, refs: &ProgramSoundRefs) -> ProgramSoundRefs {
        let pick = |bank: &Option<String>, f: &Option<PathBuf>| {
            bank.clone()
                .or_else(|| f.as_ref().map(|p| p.display().to_string()))
        };
        ProgramSoundRefs {
            piano_a: pick(&refs.piano_a, &self.piano_a),
            piano_b: pick(&refs.piano_b, &self.piano_b),
            synth_a: pick(&refs.synth_a, &self.synth[0]),
            synth_b: pick(&refs.synth_b, &self.synth[1]),
            synth_c: pick(&refs.synth_c, &self.synth[2]),
        }
    }
}

impl BackupLibraryState {
    /// Indexes `root` as the sound folder (replacing any earlier one). Returns the number of
    /// sounds found. Does not touch the config file (see [`Self::remember_sound_folder`]).
    pub fn set_sound_folder(&mut self, root: &Path) -> Result<usize, String> {
        let folder = SoundFolder::scan(root)?;
        let n = folder.sounds.len();
        let (np, _) = folder.total(SoundKind::Piano);
        self.status_message = format!(
            "Sound folder: {n} sounds ({np} pianos, {} samples) in {}",
            n - np,
            root.display()
        );
        self.error_message = None;
        self.sound_folder = Some(folder);
        self.list_folder_sounds();
        Ok(n)
    }

    /// The indexed sound folder, if any.
    pub fn sound_folder(&self) -> Option<&SoundFolder> {
        self.sound_folder.as_ref()
    }

    /// Indexes `root` and stores it in `config` so the next start opens it again.
    pub fn remember_sound_folder(&mut self, root: &Path, config: Option<&Path>) {
        match self.set_sound_folder(root) {
            Ok(_) => {
                // Its backup and bundles open too, as on start-up.
                self.open_folder_libraries();
                if let Some(cfg) = config {
                    let saved = root.display().to_string();
                    if let Err(e) = nord_core::user_config::update(cfg, |c| {
                        c.sound_folder = Some(saved);
                    }) {
                        self.error_message = Some(format!("Could not save the folder: {e}"));
                    }
                }
            }
            Err(e) => self.error_message = Some(format!("Sound folder: {e}")),
        }
    }

    /// Folder files for the sounds of `prog` that `refs` (the open banks) did not resolve: the
    /// exact file, else the same sound in another size or version (`SoundFolder::find_close`).
    pub fn folder_refs(&self, prog: &ProgramDecoded, refs: &ProgramSoundRefs) -> FolderRefs {
        let Some(folder) = &self.sound_folder else {
            return FolderRefs::default();
        };
        let find = |bank: &Option<String>, kind, hash| {
            if bank.is_some() {
                None
            } else {
                folder.find_close(kind, hash).map(|(s, _)| s.path.clone())
            }
        };
        let layers = [
            (&prog.synth.layer_a, &refs.synth_a),
            (&prog.synth.layer_b, &refs.synth_b),
            (&prog.synth.layer_c, &refs.synth_c),
        ];
        let synth = layers.map(|(l, bank)| {
            if l.osc_mode == SynthOscMode::Sample {
                find(bank, SoundKind::Sample, l.sample_id)
            } else {
                None
            }
        });
        FolderRefs {
            piano_a: find(
                &refs.piano_a,
                SoundKind::Piano,
                prog.piano.layer_a.name_hash,
            ),
            piano_b: find(
                &refs.piano_b,
                SoundKind::Piano,
                prog.piano.layer_b.name_hash,
            ),
            synth,
        }
    }

    /// Starts the folder dialog (answer read by [`Self::poll_folder_pick`]).
    pub fn choose_sound_folder(&mut self) {
        if self.pending_folder_pick.is_none() {
            self.pending_folder_pick = crate::file_picker::PendingPick::spawn_with(|| {
                rfd::FileDialog::new()
                    .set_title("Choose the folder with your .npno / .nsmp4 sounds")
                    .pick_folder()
            });
        }
    }

    /// Takes the folder the dialog returned, indexes it and remembers it.
    pub fn poll_folder_pick(&mut self, ctx: &egui::Context) {
        if let Some(root) = crate::file_picker::poll_slot(&mut self.pending_folder_pick, ctx) {
            let cfg = nord_core::user_config::default_config_path();
            self.remember_sound_folder(&root, cfg.as_deref());
        }
    }

    /// Draws the "Sound folder" tab list; returns the sound the user clicked.
    pub fn render_folder_tab(
        &mut self,
        ui: &mut egui::Ui,
        query: &str,
    ) -> Option<(SoundKind, PathBuf)> {
        self.poll_folder_pick(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            let label = if self.sound_folder.is_some() {
                "Change folder..."
            } else {
                "Choose folder..."
            };
            if ui
                .button(label)
                .on_hover_text("A folder with .npno pianos and .nsmp4 samples, sorted in subfolders by category. It is remembered.")
                .clicked()
            {
                self.choose_sound_folder();
            }
            if let Some(f) = &self.sound_folder {
                let (np, bp) = f.total(SoundKind::Piano);
                let (ns, bs) = f.total(SoundKind::Sample);
                ui.small(format!(
                    "{}  •  {np} pianos ({:.1} GB)  •  {ns} samples ({:.1} GB)",
                    f.root.display(),
                    bp as f64 / 1e9,
                    bs as f64 / 1e9
                ));
            }
        });
        let folder = self.sound_folder.as_ref()?;
        let mut picked = None;
        for (kind, title) in [(SoundKind::Piano, "Pianos"), (SoundKind::Sample, "Samples")] {
            for (cat, sounds) in folder.by_category(kind) {
                let shown: Vec<_> = sounds
                    .into_iter()
                    .filter(|s| query.is_empty() || s.stem.to_ascii_lowercase().contains(query))
                    .collect();
                if shown.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(format!("{title} · {cat} ({})", shown.len()))
                    .id_salt((title, &cat))
                    .default_open(!query.is_empty())
                    .show(ui, |ui| {
                        for s in shown {
                            let text = format!("{}  ({:.0} MB)", s.stem, s.size as f64 / 1e6);
                            if ui
                                .selectable_label(false, text)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                picked = Some((kind, s.path.clone()));
                            }
                        }
                    });
            }
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::nord_name_hash;

    fn folder(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ns4-gui-sf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for rel in [
            "Grand Piano/Royal Grand 6.0.npno",
            "Strings/Cello 4.1.nsmp4",
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        root
    }

    fn prog() -> ProgramDecoded {
        let mut p = ProgramDecoded::default();
        p.piano.layer_a.name_hash = nord_name_hash("Royal Grand 6.0");
        p.piano.layer_b.name_hash = nord_name_hash("Not Anywhere");
        p.synth.layer_b.osc_mode = SynthOscMode::Sample;
        p.synth.layer_b.sample_id = nord_name_hash("Cello 4.1");
        // Same id but not in Sample mode: never looked up.
        p.synth.layer_c.sample_id = nord_name_hash("Cello 4.1");
        p
    }

    #[test]
    fn a_program_finds_the_sounds_its_banks_lack_in_the_folder() {
        let root = folder("refs");
        let mut lib = BackupLibraryState::new();
        assert_eq!(
            lib.folder_refs(&prog(), &ProgramSoundRefs::default()),
            FolderRefs::default()
        );
        assert_eq!(lib.set_sound_folder(&root).unwrap(), 2);
        assert!(lib.status_message.contains("1 pianos, 1 samples"));

        let fr = lib.folder_refs(&prog(), &ProgramSoundRefs::default());
        assert!(fr
            .piano_a
            .as_ref()
            .unwrap()
            .ends_with("Royal Grand 6.0.npno"));
        assert_eq!(fr.piano_b, None);
        assert!(fr.synth[1].as_ref().unwrap().ends_with("Cello 4.1.nsmp4"));
        assert_eq!((fr.synth[0].clone(), fr.synth[2].clone()), (None, None));
        assert_eq!(fr.count(), 2);

        // A bank that holds the piano wins over the folder.
        let banked = ProgramSoundRefs {
            piano_a: Some("Piano/Grand/Royal Grand 6.0.npno".into()),
            ..Default::default()
        };
        let fr2 = lib.folder_refs(&prog(), &banked);
        assert_eq!(fr2.piano_a, None);
        let filled = fr2.fill(&banked);
        assert_eq!(
            filled.piano_a.as_deref(),
            Some("Piano/Grand/Royal Grand 6.0.npno")
        );
        assert!(filled.synth_b.unwrap().ends_with("Cello 4.1.nsmp4"));
        assert_eq!(filled.piano_b, None);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_program_made_with_another_version_of_the_piano_still_finds_it() {
        let root = folder("close");
        let mut lib = BackupLibraryState::new();
        lib.set_sound_folder(&root).unwrap();
        let mut p = ProgramDecoded::default();
        p.piano.layer_a.name_hash = nord_name_hash("Royal Grand Lrg 5.3");
        let fr = lib.folder_refs(&p, &ProgramSoundRefs::default());
        assert!(fr.piano_a.unwrap().ends_with("Royal Grand 6.0.npno"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn loading_a_program_fetches_a_missing_piano_from_the_folder() {
        use super::super::support::build_synthetic_zip_stored;
        use crate::panel::FwMessage;
        let root = folder("load");
        let mut p = ProgramDecoded::default();
        p.piano.layer_a.enabled = true;
        p.piano.layer_a.name_hash = nord_name_hash("Royal Grand 6.0");
        let bytes = p.to_cbin_file(0, 0).unwrap().to_bytes();
        let zip = build_synthetic_zip_stored(&[("Program/Bank A/Royal.ns4p", &bytes)]);
        let backup = root.join("lib.ns4b");
        std::fs::write(&backup, zip).unwrap();

        let (audio, _rx) = crate::audio::AudioHandle::new();
        let mut panel = crate::panel::Stage4PanelState::default();
        let mut lib = BackupLibraryState::new();
        lib.open_backup_path(&backup).unwrap();

        // Without the folder: the firmware's "Piano not found".
        lib.load_program_entry("Program/Bank A/Royal.ns4p", &mut panel, &audio);
        assert!(lib.notices.contains(&FwMessage::PianoNotFound));
        assert_eq!(lib.pending_jobs, 0);

        // With it: no notice, and the folder file is decoded (the stub fails to decode, which
        // proves the right file was read).
        lib.notices.clear();
        lib.set_sound_folder(&root).unwrap();
        lib.load_program_entry("Program/Bank A/Royal.ns4p", &mut panel, &audio);
        assert!(!lib.notices.contains(&FwMessage::PianoNotFound));
        assert_eq!(lib.pending_jobs, 1);
        assert!(
            lib.status_message.contains("+1 resolved"),
            "{}",
            lib.status_message
        );
        let outcome = lib
            .result_rx
            .recv_timeout(std::time::Duration::from_secs(5));
        assert!(
            matches!(outcome, Ok(super::super::LibraryLoadOutcome::Error(ref e)) if e.starts_with("NPNO decode")),
            "{outcome:?}"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_folder_is_remembered_in_the_config_and_a_bad_folder_is_reported() {
        let root = folder("cfg");
        let cfg = std::env::temp_dir()
            .join(format!("ns4-gui-sf-cfg-{}", std::process::id()))
            .join("config.json");
        let mut lib = BackupLibraryState::new();
        lib.remember_sound_folder(&root, Some(&cfg));
        assert_eq!(
            nord_core::user_config::saved_sound_folder(&cfg).unwrap(),
            Some(root.clone())
        );
        assert!(lib.sound_folder().is_some());
        lib.remember_sound_folder(Path::new("/nao/existe"), Some(&cfg));
        assert!(lib
            .error_message
            .as_deref()
            .unwrap()
            .starts_with("Sound folder:"));
        assert!(lib.sound_folder().is_some(), "the earlier folder stays");
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(cfg.parent().unwrap()).ok();
    }
}
