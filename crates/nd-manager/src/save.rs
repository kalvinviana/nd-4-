//! Writes the plan into a new backup: the base backup is copied entry by entry and only the
//! changed programs, the sounds the user added or removed, and the pianos and samples placed
//! programs need are written (`nord_core::cbin::rewrite_backup_file`,
//! `docs/specs/cbin-and-presets.md` section 5.5). A backup that would not fit the instrument's
//! memory (`sounds.rs`) is refused.

use crate::library::{Library, SoundHashes};
use crate::plan::Plan;
use crate::sounds::{self, file_size, folder_dest, Usage};
use nord_core::cbin::{
    rewrite_backup_file, store_edits, CbinFile, EntryEdit, ProgramPut, SlotIndex, SoundFolder,
    SoundKind,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Folder for an imported piano whose bundle path is not under `Piano/`.
/// ASSUMED: the instrument finds pianos by the name hash of the file stem, not by folder
/// (the factory backup keeps them in `Piano/<Type>/`); confirm by restoring on hardware.
pub const IMPORTED_PIANO_DIR: &str = "Piano/Imported/";
/// Folder for an imported sample whose bundle path is not under `Samp Lib/` (same ASSUMED).
pub const IMPORTED_SAMPLE_DIR: &str = "Samp Lib/Imported/";

/// Where an automatically copied sound comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundSource {
    /// Entry of an open library.
    Lib { lib: usize, entry: String },
    /// File of the sound folder.
    File(PathBuf),
}

/// A sound copied because a placed program uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoSound {
    pub dest: String,
    pub size: u64,
    pub source: SoundSource,
}

/// What a save will write, computed without reading any sound data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preview {
    pub auto: Vec<AutoSound>,
    /// Sounds a placed program uses that no open library and not the folder holds.
    pub missing: usize,
    pub usage: Usage,
}

/// What a save did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveSummary {
    /// Programs written (placed, moved or renamed).
    pub programs: usize,
    /// Slots emptied.
    pub cleared: usize,
    /// Pianos and samples copied in (for programs, or added by the user).
    pub sounds_added: Vec<String>,
    /// Pianos and samples left out of the base.
    pub sounds_removed: usize,
    /// Bytes of the copied sounds.
    pub sound_bytes: u64,
    /// Sounds a placed program uses that nothing open holds (the program plays without them).
    pub sounds_missing: usize,
    /// Memory used on the instrument by the saved backup.
    pub usage: Usage,
}

/// The automatic sound copies and the memory use of `plan` (program headers are read, no
/// sound data).
pub fn preview(
    plan: &Plan,
    libs: &[Library],
    folder: Option<&SoundFolder>,
) -> Result<Preview, String> {
    let base = libs.get(plan.base).ok_or("backup base não está aberto")?;
    let mut out = Preview::default();
    let mut taken: HashSet<String> = HashSet::new();
    for (_, slot) in plan.changes() {
        let Some(slot) = slot else { continue };
        if slot.lib == plan.base {
            continue;
        }
        let src = libs.get(slot.lib).ok_or("biblioteca fechada")?;
        let h = SoundHashes::of_bytes(&src.read(&slot.entry)?);
        let wanted = h
            .pianos
            .iter()
            .map(|&x| (SoundKind::Piano, x))
            .chain(h.samples.iter().map(|&x| (SoundKind::Sample, x)));
        for (kind, hash) in wanted {
            if on_instrument(plan, base, kind, hash) {
                continue;
            }
            let Some(auto) = find_source(slot.lib, src, folder, kind, hash) else {
                out.missing += 1;
                continue;
            };
            if taken.insert(auto.dest.clone()) {
                out.auto.push(auto);
            }
        }
    }
    let sizes: Vec<(String, u64)> = out.auto.iter().map(|a| (a.dest.clone(), a.size)).collect();
    out.usage = sounds::usage(base, &plan.sounds, &file_size, &sizes);
    Ok(out)
}

/// The sound with `hash`: from the program's own library first, else the sound folder (the
/// exact file, else the same sound in another size or version).
fn find_source(
    lib_id: usize,
    src: &Library,
    folder: Option<&SoundFolder>,
    kind: SoundKind,
    hash: u32,
) -> Option<AutoSound> {
    let (found, fallback) = match kind {
        SoundKind::Piano => (src.piano_entry(hash), IMPORTED_PIANO_DIR),
        SoundKind::Sample => (src.sample_entry(hash), IMPORTED_SAMPLE_DIR),
    };
    if let Some(entry) = found {
        return Some(AutoSound {
            dest: dest_path(entry, fallback),
            size: src.entry_size(entry),
            source: SoundSource::Lib {
                lib: lib_id,
                entry: entry.to_string(),
            },
        });
    }
    let (f, _) = folder?.find_close(kind, hash)?;
    let file = f
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sound");
    Some(AutoSound {
        dest: folder_dest(kind, &f.category, file),
        size: f.size,
        source: SoundSource::File(f.path.clone()),
    })
}

/// `true` when a sound with this hash stays on the instrument: kept from the base or added.
fn on_instrument(plan: &Plan, base: &Library, kind: SoundKind, hash: u32) -> bool {
    let in_base = match kind {
        SoundKind::Piano => base.piano_entry(hash),
        SoundKind::Sample => base.sample_entry(hash),
    }
    .is_some_and(|e| !plan.sounds.removed.contains(e));
    in_base
        || plan.sounds.added.keys().any(|k| {
            sounds::kind_of_entry(k) == Some(kind)
                && nord_core::cbin::nord_name_hash_matches(&crate::library::stem(k), hash)
        })
}

/// Archive edits for `plan` over its base library `libs[plan.base]`.
pub fn edits(
    plan: &Plan,
    libs: &[Library],
    folder: Option<&SoundFolder>,
) -> Result<(Vec<EntryEdit>, SaveSummary), String> {
    let base = libs.get(plan.base).ok_or("backup base não está aberto")?;
    let pv = preview(plan, libs, folder)?;
    let mut summary = SaveSummary {
        sounds_missing: pv.missing,
        usage: pv.usage,
        ..Default::default()
    };
    let mut puts = Vec::new();
    let mut cleared = Vec::new();
    for ((bank, loc), slot) in plan.changes() {
        let Some(slot) = slot else {
            cleared.push((bank, loc));
            summary.cleared += 1;
            continue;
        };
        let src = libs
            .get(slot.lib)
            .ok_or_else(|| format!("biblioteca de '{}' foi fechada", slot.name))?;
        let bytes = src.read(&slot.entry)?;
        let file = CbinFile::parse(&bytes).map_err(|e| format!("{}: {e}", slot.entry))?;
        puts.push(
            ProgramPut::from_file(bank, loc, &slot.name, &file)
                .map_err(|e| format!("{}: {e}", slot.entry))?,
        );
        summary.programs += 1;
    }
    let mut all = store_edits(&slot_index(base), &puts, &cleared, &[]);

    for name in &plan.sounds.removed {
        if !plan.sounds.added.contains_key(name) {
            all.push(EntryEdit::Remove { name: name.clone() });
            summary.sounds_removed += 1;
        }
    }
    let user = plan
        .sounds
        .added
        .iter()
        .map(|(d, p)| (d.clone(), SoundSource::File(p.clone())));
    let auto = pv
        .auto
        .into_iter()
        .filter(|a| !plan.sounds.added.contains_key(&a.dest))
        .map(|a| (a.dest, a.source));
    for (dest, source) in user.chain(auto) {
        let data = match &source {
            SoundSource::Lib { lib, entry } => libs[*lib].read(entry)?,
            SoundSource::File(p) => {
                std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?
            }
        };
        summary.sound_bytes += data.len() as u64;
        summary.sounds_added.push(dest.clone());
        all.push(EntryEdit::Put { name: dest, data });
    }
    Ok((all, summary))
}

/// Path of an imported sound: kept when it already sits in the backup's `Piano/` or
/// `Samp Lib/` tree, else the file name under `fallback`.
pub fn dest_path(entry: &str, fallback: &str) -> String {
    if entry.starts_with("Piano/") || entry.starts_with("Samp Lib/") {
        entry.to_string()
    } else {
        let file = entry.rsplit('/').next().unwrap_or(entry);
        format!("{fallback}{file}")
    }
}

fn slot_index(base: &Library) -> SlotIndex {
    SlotIndex {
        programs: base
            .programs
            .iter()
            .map(|p| (p.bank, p.loc, p.entry.clone()))
            .collect(),
        lives: Vec::new(),
        names: base
            .archive
            .entries()
            .iter()
            .map(|e| e.name.clone())
            .collect(),
    }
}

/// Writes the new backup to `dst` (must differ from the base file). Refused when the sounds do
/// not fit the instrument's memory.
pub fn save(
    plan: &Plan,
    libs: &[Library],
    folder: Option<&SoundFolder>,
    dst: &Path,
) -> Result<SaveSummary, String> {
    let base = libs.get(plan.base).ok_or("backup base não está aberto")?;
    let src = base.path().ok_or("o backup base não é um arquivo")?;
    // Checked before any sound data is read.
    if let Some(msg) = preview(plan, libs, folder)?.usage.over_limit() {
        return Err(msg);
    }
    let (edits, summary) = edits(plan, libs, folder)?;
    rewrite_backup_file(src, dst, &edits).map_err(|e| format!("{e}"))?;
    Ok(summary)
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod more_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_paths_stay_in_the_backup_tree() {
        assert_eq!(
            dest_path("Piano/Grand/A.npno", IMPORTED_PIANO_DIR),
            "Piano/Grand/A.npno"
        );
        assert_eq!(
            dest_path("Other/x/B.npno", IMPORTED_PIANO_DIR),
            "Piano/Imported/B.npno"
        );
        assert_eq!(
            dest_path("C.nsmp4", IMPORTED_SAMPLE_DIR),
            "Samp Lib/Imported/C.nsmp4"
        );
    }
}
