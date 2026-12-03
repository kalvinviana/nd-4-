//! Bundles of the sound folder as banks after `H`: each `.ns4pbundle` (or a second backup) is
//! merged into the catalog like any extra bank (`banks.rs`) and its programs are laid out from
//! `I:11` on, 64 per bank, in archive-path order, one or more banks per bundle. Pack banks are for
//! playing: the panel never stores into them, and Organize / Export only see `A`..`H`
//! (`panel::bay_program::store`, `MAX_BANKS`).

use super::BackupLibraryState;
use crate::panel::bay_program::store::{BANKS, MAX_BANKS, PER_BANK};
use std::path::{Path, PathBuf};

/// One bundle shown as banks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackBank {
    /// Bundle name (file stem).
    pub label: String,
    /// First bank (`8` = `I`).
    pub first: u8,
    /// Number of banks it takes.
    pub banks: u8,
    /// Programs of the bundle that did not fit before bank `Z`.
    pub left_out: usize,
}

impl PackBank {
    /// `"I"` or `"I-J"`.
    pub fn letters(&self) -> String {
        let a = (b'A' + self.first) as char;
        if self.banks <= 1 {
            a.to_string()
        } else {
            format!("{a}-{}", (b'A' + self.first + self.banks - 1) as char)
        }
    }
}

impl BackupLibraryState {
    /// Banks the panel browses: the instrument's 8 plus the pack banks.
    pub fn active_bank_count(&self) -> u8 {
        BANKS + self.pack_banks.iter().map(|p| p.banks).sum::<u8>()
    }

    /// `"I:11"`-style place of a program shown in a pack bank (`None` for `A`..`H` programs).
    pub fn pack_label_of(&self, entry: &str) -> Option<String> {
        let first = u16::from(BANKS) * PER_BANK;
        self.program_slots
            .iter()
            .find(|(i, k)| *i >= first && k == entry)
            .map(|(i, _)| {
                let bank = (b'A' + (i / PER_BANK) as u8) as char;
                format!("{bank}:{}{}", (i % PER_BANK) / 8 + 1, i % 8 + 1)
            })
    }

    /// Place and bundle name of a program shown in a pack bank: `("I:11", "Filipe Martins")`.
    pub fn pack_of(&self, entry: &str) -> Option<(String, String)> {
        let place = self.pack_label_of(entry)?;
        let bank = place.bytes().next()?.checked_sub(b'A')?;
        let pack = self
            .pack_banks
            .iter()
            .find(|p| (p.first..p.first + p.banks).contains(&bank))?;
        Some((place, pack.label.clone()))
    }

    /// The bundles shown as banks.
    pub fn pack_banks(&self) -> &[PackBank] {
        &self.pack_banks
    }

    /// Opens `path` as pack banks after the ones already shown. With nothing open yet it becomes
    /// the primary bank instead (`A`..`H` at its own locations) and `None` is returned.
    pub fn open_pack(&mut self, path: &Path) -> Result<Option<PackBank>, String> {
        let merge = self.add_backup_path(path)?;
        if merge.primary || merge.already_open {
            return Ok(None);
        }
        let bank = self.extra_banks.len();
        let mut keys: Vec<(String, String)> = self
            .origin
            .iter()
            .filter(|(k, (b, _))| *b == bank && k.to_ascii_lowercase().ends_with(".ns4p"))
            .map(|(k, (_, real))| (real.clone(), k.clone()))
            .collect();
        keys.sort();

        let first = self.active_bank_count();
        let room = usize::from(MAX_BANKS.saturating_sub(first)) * usize::from(PER_BANK);
        let shown = keys.len().min(room);
        let banks = shown.div_ceil(usize::from(PER_BANK)) as u8;
        let base = u16::from(first) * PER_BANK;
        for (i, (_, key)) in keys.iter().take(shown).enumerate() {
            self.program_slots.push((base + i as u16, key.clone()));
        }
        let pack = PackBank {
            label: path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            first,
            banks,
            left_out: keys.len() - shown,
        };
        if banks > 0 {
            self.pack_banks.push(pack.clone());
            self.layout_rev = self.layout_rev.wrapping_add(1);
        }
        Ok(Some(pack))
    }

    /// Opens the libraries of the sound folder: the first backup as the primary bank when none is
    /// open, then every bundle as pack banks. Returns how many opened; errors go to the status.
    pub fn open_folder_libraries(&mut self) -> usize {
        let Some(folder) = &self.sound_folder else {
            return 0;
        };
        let libs: Vec<PathBuf> = folder.libraries.clone();
        let is_backup = |p: &PathBuf| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ns4b"))
        };
        let mut opened = 0;
        let mut errors = Vec::new();
        if self.archive.is_none() {
            if let Some(b) = libs.iter().find(|p| is_backup(p)) {
                match self.open_backup_path(b) {
                    Ok(()) => opened += 1,
                    Err(e) => errors.push(format!("{}: {e}", b.display())),
                }
            }
        }
        let open_now: Vec<PathBuf> = self
            .bank_paths()
            .into_iter()
            .map(Path::to_path_buf)
            .collect();
        for p in libs
            .iter()
            .filter(|p| !is_backup(p) && !open_now.contains(p))
        {
            match self.open_pack(p) {
                Ok(_) => opened += 1,
                Err(e) => errors.push(format!("{}: {e}", p.display())),
            }
        }
        let packs: Vec<String> = self
            .pack_banks
            .iter()
            .map(|p| format!("{} {}", p.letters(), p.label))
            .collect();
        self.status_message = if packs.is_empty() {
            format!("Sound folder: {opened} libraries opened")
        } else {
            format!("Pack banks: {}", packs.join(" · "))
        };
        if !errors.is_empty() {
            self.error_message = Some(errors.join("; "));
        }
        opened
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::build_synthetic_zip_stored;
    use super::*;
    use nord_core::cbin::ProgramDecoded;

    fn prog(name: &str, bank: u16, loc: u16) -> (String, Vec<u8>) {
        let p = ProgramDecoded {
            name: name.into(),
            ..Default::default()
        };
        (
            format!("Program/Bank {}/{name}.ns4p", (b'A' + bank as u8) as char),
            p.to_cbin_file(bank, loc).unwrap().to_bytes(),
        )
    }

    fn write(root: &Path, rel: &str, progs: &[(String, Vec<u8>)]) -> PathBuf {
        let refs: Vec<(&str, &[u8])> = progs
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, build_synthetic_zip_stored(&refs)).unwrap();
        p
    }

    fn root(tag: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("ns4-packs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(&r).unwrap();
        r
    }

    #[test]
    fn bundles_become_banks_after_h_in_folder_order() {
        let r = root("order");
        write(&r, "Factory.ns4b", &[prog("Grand Lady", 0, 0)]);
        let many: Vec<_> = (0..70)
            .map(|i| prog(&format!("K{i:02}"), 6, (i % 64) as u16))
            .collect();
        write(&r, "bundle/Big Pack.ns4pbundle", &many);
        write(
            &r,
            "bundle/Lo-Fi.ns4pbundle",
            &[prog("Dusty", 6, 0), prog("Tape", 6, 1)],
        );

        let mut lib = BackupLibraryState::new();
        lib.set_sound_folder(&r).unwrap();
        assert_eq!(lib.open_folder_libraries(), 3);
        assert_eq!(
            lib.backup_path.as_deref(),
            Some(r.join("Factory.ns4b").as_path())
        );
        let packs: Vec<_> = lib
            .pack_banks()
            .iter()
            .map(|p| (p.letters(), p.label.clone()))
            .collect();
        assert_eq!(
            packs,
            vec![
                ("I-J".to_string(), "Big Pack".to_string()),
                ("K".to_string(), "Lo-Fi".to_string())
            ]
        );
        assert_eq!(lib.active_bank_count(), 11);
        assert!(
            lib.status_message.contains("I-J Big Pack · K Lo-Fi"),
            "{}",
            lib.status_message
        );

        let at = |i: u16| {
            lib.program_slots
                .iter()
                .find(|(x, _)| *x == i)
                .map(|(_, k)| k.clone())
        };
        assert_eq!(
            at(0).as_deref(),
            Some("Program/Bank A/Grand Lady.ns4p"),
            "factory stays at A:11"
        );
        assert!(at(8 * 64).unwrap().contains("K00"), "I:11");
        assert!(at(9 * 64 + 5).unwrap().contains("K69"), "J:16");
        assert!(at(10 * 64).unwrap().contains("Dusty"), "K:11");
        assert!(at(10 * 64 + 1).unwrap().contains("Tape"), "K:12");

        // Opening again changes nothing; closing every bank drops the packs.
        assert_eq!(
            lib.open_pack(&r.join("bundle/Lo-Fi.ns4pbundle")).unwrap(),
            None
        );
        lib.close_banks();
        assert_eq!(lib.active_bank_count(), 8);
        std::fs::remove_dir_all(&r).ok();
    }

    #[test]
    fn the_panel_bank_buttons_reach_a_pack_and_load_its_program() {
        use crate::panel::LoadRequest;
        let r = root("panel");
        write(&r, "Factory.ns4b", &[prog("Grand Lady", 0, 0)]);
        write(&r, "bundle/Lo-Fi.ns4pbundle", &[prog("Dusty", 6, 0)]);
        let mut lib = BackupLibraryState::new();
        lib.set_sound_folder(&r).unwrap();
        lib.open_folder_libraries();

        let (audio, _rx) = crate::audio::AudioHandle::new();
        let mut panel = crate::panel::Stage4PanelState::default();
        lib.sync_program_panel(&mut panel, &audio);
        // Shift + BANK left from A: past A comes the last bank, the pack bank I; then program
        // button 1 loads I:11 (BANK only moves the browse position, as on the instrument).
        panel.program_ui.page(-1, true);
        assert_eq!(panel.program_ui.browse.label(), "I:11");
        panel.program_ui.program_button(1);
        assert_eq!(panel.program_ui.loc.label(), "I:11");
        // The display shows the pack place once the program loads, not its header's G:11.
        let key = lib
            .program_slots
            .iter()
            .find(|(i, _)| *i == 8 * 64)
            .unwrap()
            .1
            .clone();
        assert_eq!(lib.pack_label_of(&key).as_deref(), Some("I:11"));
        assert_eq!(lib.pack_label_of("Program/Bank A/Grand Lady.ns4p"), None);
        let pack = lib.pack_banks()[0].label.clone();
        assert_eq!(lib.pack_of(&key), Some(("I:11".to_string(), pack.clone())));
        assert_eq!(lib.pack_of("Program/Bank A/Grand Lady.ns4p"), None);
        lib.load_program_entry(&key, &mut panel, &audio);
        assert_eq!(panel.prog_id, "I:11");
        assert_eq!(panel.prog_pack.as_deref(), Some(pack.as_str()));
        assert_eq!(panel.program_ui.title, "Dusty");
        let reqs = panel.program_ui.take_requests();
        assert!(
            reqs.iter()
                .any(|q| matches!(q, LoadRequest::Program(e) if e.contains("Dusty"))),
            "{reqs:?}"
        );
        // And on to A again.
        panel.program_ui.page(1, true);
        assert_eq!(panel.program_ui.browse.label(), "A:11");
        crate::panel::bay_program::store::set_active_banks(8);
        std::fs::remove_dir_all(&r).ok();
    }

    #[test]
    fn a_bundle_alone_becomes_the_primary_bank_and_packs_stop_at_z() {
        let r = root("alone");
        let pack = write(&r, "Solo.ns4pbundle", &[prog("Solo", 6, 3)]);
        let mut lib = BackupLibraryState::new();
        assert_eq!(
            lib.open_pack(&pack).unwrap(),
            None,
            "nothing open: it is the primary"
        );
        assert!(lib.pack_banks().is_empty());

        let big: Vec<_> = (0..64 * 19)
            .map(|i| prog(&format!("P{i:04}"), 0, 0))
            .collect();
        let huge = write(&r, "Huge.ns4pbundle", &big);
        let p = lib.open_pack(&huge).unwrap().unwrap();
        assert_eq!((p.first, p.banks, p.left_out), (8, 18, 64));
        assert_eq!(lib.active_bank_count(), MAX_BANKS);
        assert_eq!(p.letters(), "I-Z");
        std::fs::remove_dir_all(&r).ok();
    }
}
