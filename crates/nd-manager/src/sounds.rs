//! The pianos and samples the saved backup will put on the instrument, against its memory.
//!
//! Three sources fill the instrument: sounds already in the base backup (kept unless the user
//! removes them), sounds the user adds from the sound folder, and sounds copied automatically
//! because a placed program uses them (`save.rs`). [`Usage`] totals them per memory.

use crate::library::Library;
use nord_core::cbin::{SoundFolder, SoundKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Piano memory of the Nord Stage 4.
/// VERIFIED (spec sheet): "2 GB memory for Nord Piano Library sounds" (nordkeyboards.com product
/// specifications, retailer copies checked 2026-12-03).
/// ASSUMED: binary gigabytes (2 x 1024^3 bytes) and file size = memory used; confirm against the
/// memory figure Nord Sound Manager shows for a known set of pianos.
pub const PIANO_MEMORY: u64 = 2 * 1024 * 1024 * 1024;

/// Sample memory of the Nord Stage 4: "1 GB memory for Nord Sample Library" (same source and
/// same ASSUMED unit and size rule as [`PIANO_MEMORY`]).
pub const SAMPLE_MEMORY: u64 = 1024 * 1024 * 1024;

/// Memory of `kind`.
pub fn memory_of(kind: SoundKind) -> u64 {
    match kind {
        SoundKind::Piano => PIANO_MEMORY,
        SoundKind::Sample => SAMPLE_MEMORY,
    }
}

/// Kind of an archive entry by extension.
pub fn kind_of_entry(entry: &str) -> Option<SoundKind> {
    SoundKind::of_path(std::path::Path::new(entry))
}

/// Archive path for a folder sound: `Piano/<category>/<file>` or `Samp Lib/<category>/<file>`.
/// ASSUMED: the instrument resolves sounds by file stem hash, not folder (see `save.rs`).
pub fn folder_dest(kind: SoundKind, category: &str, file_name: &str) -> String {
    let top = match kind {
        SoundKind::Piano => "Piano",
        SoundKind::Sample => "Samp Lib",
    };
    let cat = category.replace(['/', '\\'], "-");
    let cat = if cat.trim().is_empty() || cat.starts_with('(') {
        "Imported".to_string()
    } else {
        cat
    };
    format!("{top}/{cat}/{file_name}")
}

/// The user's choices about the instrument's sounds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyboardSounds {
    /// Base backup entries the new backup leaves out.
    pub removed: BTreeSet<String>,
    /// Folder files added: archive path -> file on disk.
    pub added: BTreeMap<String, PathBuf>,
}

impl KeyboardSounds {
    /// `true` when nothing was added or removed.
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.added.is_empty()
    }

    /// Adds folder sound `path` (of `kind`, in `category`); returns its archive path.
    pub fn add(&mut self, kind: SoundKind, category: &str, path: PathBuf) -> String {
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sound")
            .to_string();
        let dest = folder_dest(kind, category, &file);
        self.added.insert(dest.clone(), path);
        dest
    }

    /// `true` when a sound with this file stem is on the instrument: kept from the base or added.
    pub fn has_stem(&self, base: &Library, stem: &str) -> bool {
        let matches = |entry: &str| crate::library::stem(entry).eq_ignore_ascii_case(stem);
        self.added.keys().any(|k| matches(k))
            || base.archive.entries().iter().any(|e| {
                kind_of_entry(&e.name).is_some()
                    && !self.removed.contains(&e.name)
                    && matches(&e.name)
            })
    }
}

/// Bytes on the instrument per memory.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub piano: u64,
    pub sample: u64,
}

impl Usage {
    /// Bytes of `kind`.
    pub fn of(&self, kind: SoundKind) -> u64 {
        match kind {
            SoundKind::Piano => self.piano,
            SoundKind::Sample => self.sample,
        }
    }

    fn add(&mut self, kind: SoundKind, bytes: u64) {
        match kind {
            SoundKind::Piano => self.piano += bytes,
            SoundKind::Sample => self.sample += bytes,
        }
    }

    /// The memories over their limit, as a user message (`None` when everything fits).
    pub fn over_limit(&self) -> Option<String> {
        let over: Vec<String> = [(SoundKind::Piano, "pianos"), (SoundKind::Sample, "samples")]
            .into_iter()
            .filter(|(k, _)| self.of(*k) > memory_of(*k))
            .map(|(k, name)| format!("{name}: {} de {}", gb(self.of(k)), gb(memory_of(k))))
            .collect();
        (!over.is_empty()).then(|| {
            format!(
                "Não cabe no teclado ({}). Remova sons na aba \"Sons do teclado\".",
                over.join("; ")
            )
        })
    }
}

/// `"1.23 GB"` in binary gigabytes, the unit of the limits.
pub fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

/// Memory used by the base sounds left after `ks`, the folder sounds added and `auto`
/// (sounds copied for placed programs: archive path and size).
pub fn usage(
    base: &Library,
    ks: &KeyboardSounds,
    folder_sizes: &dyn Fn(&PathBuf) -> u64,
    auto: &[(String, u64)],
) -> Usage {
    let mut u = Usage::default();
    for e in base.archive.entries() {
        if let Some(k) = kind_of_entry(&e.name) {
            if !ks.removed.contains(&e.name) {
                u.add(k, e.uncompressed_size);
            }
        }
    }
    for (dest, path) in &ks.added {
        if let Some(k) = kind_of_entry(dest) {
            u.add(k, folder_sizes(path));
        }
    }
    for (dest, size) in auto {
        if let Some(k) = kind_of_entry(dest) {
            u.add(k, *size);
        }
    }
    u
}

/// File size on disk (0 when unreadable).
pub fn file_size(path: &PathBuf) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

/// The folder sound with file stem `stem`, if the folder holds one.
pub fn folder_by_stem<'a>(
    folder: &'a SoundFolder,
    kind: SoundKind,
    stem: &str,
) -> Option<&'a nord_core::cbin::FolderSound> {
    folder
        .sounds
        .iter()
        .find(|s| s.kind == kind && s.stem.eq_ignore_ascii_case(stem))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::base;

    #[test]
    fn the_limits_are_the_spec_sheet_memories() {
        assert_eq!(PIANO_MEMORY, 2_147_483_648);
        assert_eq!(SAMPLE_MEMORY, 1_073_741_824);
        assert_eq!(memory_of(SoundKind::Piano), PIANO_MEMORY);
        assert_eq!(gb(PIANO_MEMORY), "2.00 GB");
    }

    #[test]
    fn folder_sounds_go_under_the_backup_trees() {
        assert_eq!(
            folder_dest(SoundKind::Piano, "Grand Piano", "Royal 6.0.npno"),
            "Piano/Grand Piano/Royal 6.0.npno"
        );
        assert_eq!(
            folder_dest(SoundKind::Sample, "(sem pasta)", "Pad.nsmp4"),
            "Samp Lib/Imported/Pad.nsmp4"
        );
        assert_eq!(
            folder_dest(SoundKind::Sample, "a/b", "x.nsmp4"),
            "Samp Lib/a-b/x.nsmp4"
        );
    }

    #[test]
    fn usage_counts_kept_added_and_automatic_sounds_per_memory() {
        let b = base(); // holds Piano/Grand/Grand X.npno (7 bytes)
        let mut ks = KeyboardSounds::default();
        let sizes = |_: &PathBuf| 100u64;
        assert_eq!(
            usage(&b, &ks, &sizes, &[]),
            Usage {
                piano: 7,
                sample: 0
            }
        );
        assert!(ks.has_stem(&b, "grand x"));

        let dest = ks.add(
            SoundKind::Sample,
            "Strings",
            PathBuf::from("/s/Cello.nsmp4"),
        );
        assert_eq!(dest, "Samp Lib/Strings/Cello.nsmp4");
        ks.removed.insert("Piano/Grand/Grand X.npno".into());
        assert!(!ks.has_stem(&b, "Grand X"));
        assert!(ks.has_stem(&b, "Cello"));
        let auto = [("Piano/Electric/EP.npno".to_string(), 30u64)];
        assert_eq!(
            usage(&b, &ks, &sizes, &auto),
            Usage {
                piano: 30,
                sample: 100
            }
        );
        assert!(!ks.is_empty());
    }

    #[test]
    fn going_over_a_memory_is_reported_by_name() {
        let fits = Usage {
            piano: PIANO_MEMORY,
            sample: 0,
        };
        assert_eq!(fits.over_limit(), None);
        let over = Usage {
            piano: PIANO_MEMORY + 1,
            sample: SAMPLE_MEMORY * 2,
        };
        let msg = over.over_limit().unwrap();
        assert!(msg.contains("pianos: 2.00 GB de 2.00 GB"), "{msg}");
        assert!(msg.contains("samples: 2.00 GB de 1.00 GB"), "{msg}");
    }
}
