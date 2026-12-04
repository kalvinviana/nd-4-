//! The sound folder inside the catalog, as if its sounds were installed on the instrument: its
//! pianos join the PIANO SELECT list under the type their own header names, its samples join the
//! Synth sample pages under their folder category, and the loaders read them from disk when
//! picked. A sound whose stem the catalog already lists (an open bank, or an earlier copy in the
//! folder) is listed once.
//!
//! Folder keys look like archive entries (`Piano/<Type>/<file>`, `Samp Lib/<category>/<file>`), so
//! the panel and drawer treat them like any other; `folder_keys` maps them to their files.

use super::{short_name, BackupLibraryState};
use nord_core::cbin::SoundKind;
use nord_core::piano::category::npno_header_location;
use nord_core::piano::PianoCategory;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Bytes of a `.npno` read to find its type and position (the CBIN header).
/// VERIFIED: 48-byte CBIN header, type `u16` @ 12, location `u16` @ 14
/// (`docs/specs/cbin-and-presets.md` section 3, `piano/category.rs` tests).
const HEADER_LEN: usize = 48;

/// Type and in-type position of a `.npno` on disk, from its header; else the folder name, else
/// Grand at the end.
pub fn piano_type_of(path: &Path, category: &str) -> (PianoCategory, u16) {
    let mut buf = [0u8; HEADER_LEN];
    let header = std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut buf))
        .is_ok();
    let cat = header
        .then(|| PianoCategory::from_npno_header(&buf))
        .flatten()
        .or_else(|| PianoCategory::from_folder(category))
        .unwrap_or(PianoCategory::Grand);
    let loc = header
        .then(|| npno_header_location(&buf))
        .flatten()
        .unwrap_or(u16::MAX);
    (cat, loc)
}

impl BackupLibraryState {
    /// Takes the folder's sounds out of the catalog lists (before a bank is merged, so its
    /// entries keep their plain names).
    pub(super) fn unlist_folder_sounds(&mut self) {
        if self.folder_keys.is_empty() {
            return;
        }
        let keys = &self.folder_keys;
        let (pianos, types): (Vec<String>, Vec<PianoCategory>) = self
            .pianos
            .iter()
            .cloned()
            .zip(self.piano_types.iter().copied())
            .filter(|(k, _)| !keys.contains_key(k))
            .unzip();
        self.pianos = pianos;
        self.piano_types = types;
        self.samples.retain(|k| !keys.contains_key(k));
        self.folder_keys.clear();
        self.folder_paths.clear();
    }

    /// Lists the folder's pianos and samples in the catalog (after the banks' own entries).
    pub(super) fn list_folder_sounds(&mut self) {
        self.unlist_folder_sounds();
        let Some(folder) = self.sound_folder.clone() else {
            return;
        };
        let mut seen: HashSet<String> = self
            .pianos
            .iter()
            .chain(&self.samples)
            .map(|k| short_name(k).to_lowercase())
            .collect();
        let mut pianos: Vec<(PianoCategory, u16, String, PathBuf)> = Vec::new();
        for s in &folder.sounds {
            if !seen.insert(s.stem.to_lowercase()) {
                continue;
            }
            let file = s
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match s.kind {
                SoundKind::Piano => {
                    let (cat, loc) = piano_type_of(&s.path, &s.category);
                    let key = format!("Piano/{}/{file}", cat.label().replace('/', "-"));
                    pianos.push((cat, loc, key, s.path.clone()));
                }
                SoundKind::Sample => {
                    let key = format!("Samp Lib/{}/{file}", s.category.replace('/', "-"));
                    self.samples.push(key.clone());
                    self.remember_folder_key(key, s.path.clone());
                }
            }
        }
        pianos.sort_by(|a, b| (a.0.index(), a.1, &a.2).cmp(&(b.0.index(), b.1, &b.2)));
        for (cat, _, key, path) in pianos {
            self.pianos.push(key.clone());
            self.piano_types.push(cat);
            self.remember_folder_key(key, path);
        }
        self.samples.sort();
    }

    fn remember_folder_key(&mut self, key: String, path: PathBuf) {
        self.folder_paths.insert(path.clone(), key.clone());
        self.folder_keys.insert(key, path);
    }

    /// The file behind a folder catalog key.
    pub(super) fn folder_file(&self, key: &str) -> Option<PathBuf> {
        self.folder_keys.get(key).cloned()
    }

    /// The catalog key of a folder file (`None` for a file outside the listed folder sounds).
    pub(super) fn folder_key_of(&self, path: &Path) -> Option<String> {
        self.folder_paths.get(path).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn npno_header(cat: u16, loc: u16) -> Vec<u8> {
        let mut b = vec![0u8; HEADER_LEN + 4];
        b[0..4].copy_from_slice(b"CBIN");
        b[4] = 1;
        b[8..12].copy_from_slice(b"npno");
        b[12..14].copy_from_slice(&cat.to_le_bytes());
        b[14..16].copy_from_slice(&loc.to_le_bytes());
        b
    }

    fn folder(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ns4-catf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let files: [(&str, Vec<u8>); 5] = [
            // In "Grand Piano" on disk but an Electric piano by its header.
            ("Grand Piano/Wurli 6.3.npno", npno_header(2, 4)),
            ("Grand Piano/Royal 6.1.npno", npno_header(0, 1)),
            ("Strings/Cello 4.1.nsmp4", b"x".to_vec()),
            // The same sample a second time: listed once.
            ("Mellotron/Strings/Cello 4.1.nsmp4", b"x".to_vec()),
            ("Brass/Horns 4.1.nsmp4", b"x".to_vec()),
        ];
        for (rel, data) in files {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        }
        root
    }

    #[test]
    fn folder_sounds_join_the_catalog_under_their_own_type_once_each() {
        let root = folder("list");
        let mut lib = BackupLibraryState::new();
        lib.pianos = vec!["Piano/Grand/Royal 6.1.npno".into()]; // already in a bank
        lib.piano_types = vec![PianoCategory::Grand];
        lib.set_sound_folder(&root).unwrap();

        assert_eq!(
            lib.pianos.len(),
            2,
            "Royal is listed by the bank, Wurli is added"
        );
        assert_eq!(lib.pianos[1], "Piano/Electric/Wurli 6.3.npno");
        assert_eq!(lib.piano_types[1], PianoCategory::Electric);
        // The first copy in scan order (category "Mellotron") is the one listed.
        assert_eq!(
            lib.samples,
            vec![
                "Samp Lib/Brass/Horns 4.1.nsmp4",
                "Samp Lib/Mellotron/Cello 4.1.nsmp4"
            ]
        );
        let cello = lib
            .samples
            .iter()
            .find(|k| k.contains("Cello"))
            .unwrap()
            .clone();
        let file = lib.folder_file(&cello).unwrap();
        assert!(file.ends_with("Cello 4.1.nsmp4"));
        assert_eq!(lib.folder_key_of(&file), Some(cello));

        // Taking the folder out leaves the bank's own entries.
        lib.unlist_folder_sounds();
        assert_eq!(lib.pianos, vec!["Piano/Grand/Royal 6.1.npno"]);
        assert_eq!(lib.piano_types, vec![PianoCategory::Grand]);
        assert!(lib.samples.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_piano_without_a_readable_header_falls_back_to_its_folder() {
        let root = std::env::temp_dir().join(format!("ns4-catf-hdr-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let p = root.join("x.npno");
        std::fs::write(&p, b"short").unwrap();
        assert_eq!(
            piano_type_of(&p, "Upright"),
            (PianoCategory::Upright, u16::MAX)
        );
        assert_eq!(
            piano_type_of(&p, "Whatever"),
            (PianoCategory::Grand, u16::MAX)
        );
        std::fs::write(&p, npno_header(3, 2)).unwrap();
        assert_eq!(
            piano_type_of(&p, "Upright").0,
            PianoCategory::from_index(3).unwrap()
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
