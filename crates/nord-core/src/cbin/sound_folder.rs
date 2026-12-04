//! A folder of loose Nord Piano Library (`.npno`) and Nord Sample Library (`.nsmp4`) files.
//!
//! The user's sound collection often lives on disk sorted into folders (`Grand Piano/`,
//! `Strings/`, ...) instead of inside a backup. This indexes such a folder so a program finds its
//! sounds there exactly as in a backup: by the name hash of the file stem
//! ([`super::presets::nord_name_hash_matches`], the rule of `Ns4BackupArchive::find_by_name_hash`).
//! The first folder under the root is the sound's category. Only file names and sizes are read
//! here; a sound is decoded when it is played.

use super::presets::{nord_name_hash, nord_name_hash_matches};
use super::sound_names::SoundName;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Deepest folder level scanned below the root (a guard against link loops).
/// ASSUMED: collections are at most a few levels deep (the user's has 1); 8 leaves room.
pub const MAX_DEPTH: usize = 8;

/// Category of files directly in the root folder.
pub const ROOT_CATEGORY: &str = "(sem pasta)";

/// Piano or sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SoundKind {
    /// `.npno`, the Piano section.
    Piano,
    /// `.nsmp4`, a Synth layer in Sample mode.
    Sample,
}

impl SoundKind {
    /// Kind of a file by its extension (any case), `None` for other files.
    pub fn of_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("npno") {
            Some(Self::Piano)
        } else if ext.eq_ignore_ascii_case("nsmp4") {
            Some(Self::Sample)
        } else {
            None
        }
    }
}

/// One sound file of the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSound {
    /// Full path on disk.
    pub path: PathBuf,
    /// File stem: the name the instrument shows and hashes.
    pub stem: String,
    /// First folder below the root (`ROOT_CATEGORY` for files in the root).
    pub category: String,
    pub kind: SoundKind,
    /// File size in bytes.
    pub size: u64,
}

/// How a folder sound was found for a program's hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// The file name is the one the program was made with.
    Exact,
    /// The same sound in another size or version (`sound_names`).
    Close,
}

/// Rank of a close candidate: same size as the requested spelling, then newer version, then
/// larger size. Higher wins.
type Rank = (bool, (u32, u32), Option<usize>);

/// An indexed sound folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundFolder {
    pub root: PathBuf,
    /// Every sound, sorted by kind, category, then name.
    pub sounds: Vec<FolderSound>,
    /// Stage 4 libraries found on the way: backups (`.ns4b`) and bundles (`.ns4pbundle`), sorted.
    pub libraries: Vec<PathBuf>,
    /// Name hash of every other size / version spelling -> best sound index (`sound_names`).
    close: HashMap<(SoundKind, u32), (usize, Rank)>,
}

impl SoundFolder {
    /// Scans `root` recursively. Unreadable subfolders are skipped; an unreadable root is an error.
    pub fn scan(root: &Path) -> Result<Self, String> {
        let mut sounds = Vec::new();
        let mut libraries = Vec::new();
        std::fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
        walk(root, root, 0, &mut sounds, &mut libraries);
        libraries.sort();
        sounds.sort_by(|a, b| {
            (a.kind, a.category.to_lowercase(), a.stem.to_lowercase()).cmp(&(
                b.kind,
                b.category.to_lowercase(),
                b.stem.to_lowercase(),
            ))
        });
        let close = close_index(&sounds);
        Ok(Self {
            root: root.to_path_buf(),
            sounds,
            libraries,
            close,
        })
    }

    /// Like [`Self::find`], else the same sound in another size or version, the way Nord Sound
    /// Manager maps missing pianos by name.
    pub fn find_close(&self, kind: SoundKind, hash: u32) -> Option<(&FolderSound, Match)> {
        if let Some(s) = self.find(kind, hash) {
            return Some((s, Match::Exact));
        }
        self.close
            .get(&(kind, hash))
            .map(|(i, _)| (&self.sounds[*i], Match::Close))
    }

    /// The sound of `kind` whose stem hashes to `hash` (a program's piano `name_hash` or synth
    /// `sample_id`). `None` for hash 0.
    pub fn find(&self, kind: SoundKind, hash: u32) -> Option<&FolderSound> {
        self.sounds
            .iter()
            .find(|s| s.kind == kind && nord_name_hash_matches(&s.stem, hash))
    }

    /// Sounds of `kind` grouped by category (categories in name order).
    pub fn by_category(&self, kind: SoundKind) -> BTreeMap<String, Vec<&FolderSound>> {
        let mut out: BTreeMap<String, Vec<&FolderSound>> = BTreeMap::new();
        for s in self.sounds.iter().filter(|s| s.kind == kind) {
            out.entry(s.category.clone()).or_default().push(s);
        }
        out
    }

    /// Number and total bytes of the sounds of `kind`.
    pub fn total(&self, kind: SoundKind) -> (usize, u64) {
        self.sounds
            .iter()
            .filter(|s| s.kind == kind)
            .fold((0, 0), |(n, b), s| (n + 1, b + s.size))
    }
}

fn close_index(sounds: &[FolderSound]) -> HashMap<(SoundKind, u32), (usize, Rank)> {
    let mut out: HashMap<(SoundKind, u32), (usize, Rank)> = HashMap::new();
    for (i, s) in sounds.iter().enumerate() {
        let name = SoundName::parse(&s.stem);
        let Some(version) = name.version else {
            continue;
        };
        for (spelling, size) in name.variants(s.kind == SoundKind::Piano) {
            let rank = (size == name.size, version, name.size_rank());
            for h in [
                nord_name_hash(&spelling),
                nord_name_hash(&spelling.to_ascii_uppercase()),
            ] {
                let slot = out.entry((s.kind, h)).or_insert((i, rank));
                if rank > slot.1 {
                    *slot = (i, rank);
                }
            }
        }
    }
    out
}

/// Extensions of the Stage 4 libraries a scan records.
pub const LIBRARY_EXTS: [&str; 2] = ["ns4b", "ns4pbundle"];

fn walk(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<FolderSound>,
    libs: &mut Vec<PathBuf>,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            if depth < MAX_DEPTH {
                walk(root, &path, depth + 1, out, libs);
            }
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if LIBRARY_EXTS.iter().any(|l| l.eq_ignore_ascii_case(ext)) {
            libs.push(path);
            continue;
        }
        let Some(kind) = SoundKind::of_path(&path) else {
            continue;
        };
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let category = path
            .strip_prefix(root)
            .ok()
            .and_then(|rel| {
                let mut comps = rel.components();
                let first = comps.next()?;
                comps
                    .next()
                    .map(|_| first.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| ROOT_CATEGORY.to_string());
        out.push(FolderSound {
            stem: stem.to_string(),
            category,
            kind,
            size: entry.metadata().map_or(0, |m| m.len()),
            path,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbin::nord_name_hash;

    fn tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ns4-sf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, len) in [
            ("Grand Piano/Grand Imperial 6.0.npno", 10),
            ("Grand Piano/Yamaha S6 4.1.nsmp4", 4),
            ("Strings/Deep/Cello Ens 4.1.nsmp4", 7),
            ("Strings/Violins 4.1.NSMP4", 3),
            ("Loose EP 6.0.npno", 2),
            ("readme.txt", 1),
            ("Strings/old.nsmp3", 1),
            ("bundle/Pack.ns4pbundle", 1),
            ("Factory.NS4B", 1),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![0u8; len]).unwrap();
        }
        root
    }

    #[test]
    fn a_folder_is_indexed_by_kind_and_top_folder_category() {
        let root = tree("idx");
        let f = SoundFolder::scan(&root).unwrap();
        let got: Vec<_> = f
            .sounds
            .iter()
            .map(|s| (s.kind, s.category.as_str(), s.stem.as_str(), s.size))
            .collect();
        assert_eq!(
            got,
            vec![
                (SoundKind::Piano, "(sem pasta)", "Loose EP 6.0", 2),
                (SoundKind::Piano, "Grand Piano", "Grand Imperial 6.0", 10),
                (SoundKind::Sample, "Grand Piano", "Yamaha S6 4.1", 4),
                (SoundKind::Sample, "Strings", "Cello Ens 4.1", 7),
                (SoundKind::Sample, "Strings", "Violins 4.1", 3),
            ]
        );
        assert_eq!(f.total(SoundKind::Piano), (2, 12));
        assert_eq!(f.total(SoundKind::Sample), (3, 14));
        let libs: Vec<_> = f
            .libraries
            .iter()
            .map(|p| p.strip_prefix(&root).unwrap().to_path_buf())
            .collect();
        assert_eq!(
            libs,
            vec![
                PathBuf::from("Factory.NS4B"),
                PathBuf::from("bundle/Pack.ns4pbundle")
            ]
        );
        let cats: Vec<_> = f.by_category(SoundKind::Sample).into_keys().collect();
        assert_eq!(cats, vec!["Grand Piano", "Strings"]);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn sounds_are_found_by_the_program_name_hash_like_in_a_backup() {
        let root = tree("find");
        let f = SoundFolder::scan(&root).unwrap();
        let hit = f
            .find(SoundKind::Piano, nord_name_hash("Grand Imperial 6.0"))
            .unwrap();
        assert!(hit.path.ends_with("Grand Imperial 6.0.npno"));
        // Upper-case stems match too (the archive rule).
        let up = f
            .find(SoundKind::Sample, nord_name_hash("CELLO ENS 4.1"))
            .unwrap();
        assert_eq!(up.stem, "Cello Ens 4.1");
        // A piano hash never returns a sample, and 0 / unknown hashes return nothing.
        assert!(f
            .find(SoundKind::Sample, nord_name_hash("Grand Imperial 6.0"))
            .is_none());
        assert!(f.find(SoundKind::Piano, 0).is_none());
        assert!(f.find(SoundKind::Piano, nord_name_hash("Nope")).is_none());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_program_made_with_another_size_or_version_finds_the_closest_file() {
        let root = std::env::temp_dir().join(format!("ns4-sf-close-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for rel in [
            "Electric/EP1 Deep Timbre Lrg 6.1.npno",
            "Electric/EP1 Deep Timbre XL 6.2.npno",
            "Electric/EP1 Deep Timbre Sml 6.3.npno",
            "Strings/Cello Ens 4.2.nsmp4",
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let f = SoundFolder::scan(&root).unwrap();
        let get = |kind, name: &str| {
            f.find_close(kind, nord_name_hash(name))
                .map(|(s, m)| (s.stem.clone(), m))
        };
        // Exact file wins.
        assert_eq!(
            get(SoundKind::Piano, "EP1 Deep Timbre XL 6.2"),
            Some(("EP1 Deep Timbre XL 6.2".into(), Match::Exact))
        );
        // Asked Lrg 6.0: same size (Lrg 6.1) before newer versions of other sizes.
        assert_eq!(
            get(SoundKind::Piano, "EP1 Deep Timbre Lrg 6.0"),
            Some(("EP1 Deep Timbre Lrg 6.1".into(), Match::Close))
        );
        // Asked Med 5.3 (no Med here): the newest version wins.
        assert_eq!(
            get(SoundKind::Piano, "EP1 Deep Timbre Med 5.3"),
            Some(("EP1 Deep Timbre Sml 6.3".into(), Match::Close))
        );
        // Upper-case program hashes too; samples by version only.
        assert_eq!(
            get(SoundKind::Sample, "CELLO ENS 4.1"),
            Some(("Cello Ens 4.2".into(), Match::Close))
        );
        assert_eq!(get(SoundKind::Sample, "Cello Ens Lrg 4.1"), None);
        assert_eq!(get(SoundKind::Piano, "EP2 Ideal Timbre Lrg 6.1"), None);
        assert_eq!(
            get(SoundKind::Sample, "EP1 Deep Timbre Lrg 6.0"),
            None,
            "kinds stay apart"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_missing_root_is_an_error_and_kinds_follow_the_extension() {
        assert!(SoundFolder::scan(Path::new("/nao/existe/ns4")).is_err());
        assert_eq!(
            SoundKind::of_path(Path::new("a.NPNO")),
            Some(SoundKind::Piano)
        );
        assert_eq!(
            SoundKind::of_path(Path::new("a.nsmp4")),
            Some(SoundKind::Sample)
        );
        assert_eq!(SoundKind::of_path(Path::new("a.nsmp3")), None);
        assert_eq!(SoundKind::of_path(Path::new("npno")), None);
    }
}
