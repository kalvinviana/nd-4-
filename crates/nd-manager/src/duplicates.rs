//! Byte-identical copies of sound and library files in the user's sound folder, and moving the
//! extra copies into `_repetidos/` (never deleting). One copy of each group stays in place, so
//! every program finds its sounds as before (`docs/specs/library-manager.md` section 8).

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Folder (under the sound folder) that receives the extra copies. It is skipped by [`find`].
pub const DUP_DIR: &str = "_repetidos";

/// File types compared: Nord sounds, programs and libraries.
pub const EXTS: [&str; 6] = ["npno", "nsmp4", "nsmp3", "ns4p", "ns4b", "ns4pbundle"];

/// Read size when comparing two files.
const CHUNK: usize = 1 << 20;

/// One set of identical files: the copy that stays and the extra ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DupGroup {
    pub keep: PathBuf,
    pub copies: Vec<PathBuf>,
    pub size: u64,
}

impl DupGroup {
    /// Bytes freed in the folder by moving the copies away.
    pub fn extra_bytes(&self) -> u64 {
        self.size * self.copies.len() as u64
    }
}

/// `true` for a file stem that ends in a copy marker such as `" (1)"` or `" - Copia"`.
pub fn looks_like_copy(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let paren = stem.rsplit_once(" (").is_some_and(|(_, n)| {
        n.strip_suffix(')')
            .is_some_and(|d| d.parse::<u32>().is_ok())
    });
    paren || stem.ends_with(" - copia") || stem.ends_with(" - copy") || stem.ends_with(" copy")
}

/// Order of preference for the copy that stays: no copy marker, then the shallowest and
/// shortest path, then by name.
fn keep_rank(p: &Path) -> (bool, usize, usize, PathBuf) {
    (
        looks_like_copy(p),
        p.components().count(),
        p.as_os_str().len(),
        p.to_path_buf(),
    )
}

fn has_ext(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let t = e.file_type()?;
        if t.is_dir() {
            if p.file_name().is_some_and(|n| n == DUP_DIR) {
                continue;
            }
            walk(&p, out)?;
        } else if t.is_file() && has_ext(&p) {
            out.push((p, e.metadata()?.len()));
        }
    }
    Ok(())
}

/// `true` when the two files have the same bytes.
fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut fa, mut fb) = (File::open(a)?, File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        let na = read_full(&mut fa, &mut ba)?;
        let nb = read_full(&mut fb, &mut bb)?;
        if na != nb || ba[..na] != bb[..nb] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
    }
}

fn read_full(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Groups of byte-identical files under `root` (skipping [`DUP_DIR`]), biggest savings first.
/// Only files of equal size are read, so a folder without duplicates costs one directory walk.
pub fn find(root: &Path, mut progress: impl FnMut(&Path)) -> io::Result<Vec<DupGroup>> {
    let mut files = Vec::new();
    walk(root, &mut files)?;
    files.sort_by_key(|(_, s)| *s);
    let mut groups = Vec::new();
    for same in files.chunk_by(|a, b| a.1 == b.1) {
        if same.len() < 2 || same[0].1 == 0 {
            continue;
        }
        // Split the files of one size into sets of identical content.
        let mut sets: Vec<Vec<PathBuf>> = Vec::new();
        for (p, _) in same {
            progress(p);
            let mut placed = false;
            for set in &mut sets {
                if same_bytes(&set[0], p)? {
                    set.push(p.clone());
                    placed = true;
                    break;
                }
            }
            if !placed {
                sets.push(vec![p.clone()]);
            }
        }
        for mut set in sets.into_iter().filter(|s| s.len() > 1) {
            set.sort_by_key(|p| keep_rank(p));
            let keep = set.remove(0);
            groups.push(DupGroup {
                keep,
                copies: set,
                size: same[0].1,
            });
        }
    }
    groups.sort_by(|a, b| {
        b.extra_bytes()
            .cmp(&a.extra_bytes())
            .then(a.keep.cmp(&b.keep))
    });
    Ok(groups)
}

/// Result of [`move_copies`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moved {
    pub files: usize,
    pub bytes: u64,
    /// The list written next to the moved files.
    pub note: PathBuf,
}

/// Free destination for `rel` under `dir`: the same relative path, or with ` (2)`, ` (3)`...
fn free_dest(dir: &Path, rel: &Path) -> PathBuf {
    let first = dir.join(rel);
    if !first.exists() {
        return first;
    }
    let stem = rel
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo");
    let ext = rel.extension().and_then(|s| s.to_str()).unwrap_or("");
    (2..)
        .map(|n| first.with_file_name(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .expect("an unused name exists")
}

/// Move every extra copy into `root/_repetidos/`, keeping its folder structure, and write a
/// `LEIA-ME.txt` there that lists where each file came from and which copy stayed. Nothing is
/// deleted; moving the files back restores the folder.
pub fn move_copies(root: &Path, groups: &[DupGroup]) -> io::Result<Moved> {
    let dir = root.join(DUP_DIR);
    fs::create_dir_all(&dir)?;
    let mut note = String::from(
        "Cópias idênticas movidas pelo Gerenciador ND. Nada foi apagado.\n\
         Para desfazer, mova os arquivos de volta para o caminho de origem.\n\n",
    );
    let mut out = Moved::default();
    for g in groups {
        for c in &g.copies {
            let rel = c.strip_prefix(root).unwrap_or(c);
            let dst = free_dest(&dir, rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(c, &dst)?;
            note.push_str(&format!(
                "{}\n  movido para: {}\n  cópia que ficou: {}\n",
                c.display(),
                dst.display(),
                g.keep.display()
            ));
            out.files += 1;
            out.bytes += g.size;
        }
    }
    out.note = free_dest(&dir, Path::new("LEIA-ME.txt"));
    fs::write(&out.note, note)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ndm-dup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn copy_markers_are_recognized() {
        assert!(looks_like_copy(Path::new("a/Grand (1).npno")));
        assert!(looks_like_copy(Path::new("Grand - Copia.npno")));
        assert!(!looks_like_copy(Path::new("Grand (Lrg).npno")));
        assert!(!looks_like_copy(Path::new("Grand Lrg 6.2.npno")));
    }

    #[test]
    fn finds_identical_files_and_keeps_the_original_name() {
        let r = tmp("find");
        let a = put(&r, "Piano/Grand/Royal.npno", b"same bytes");
        let b = put(&r, "Piano/Grand/Royal (1).npno", b"same bytes");
        let c = put(&r, "Outros/Royal.npno", b"same bytes");
        put(&r, "Piano/Other.npno", b"diff bytes"); // same size, other content
        put(&r, "notas.txt", b"same bytes"); // not a Nord file
        put(&r, "_repetidos/Royal.npno", b"same bytes"); // already moved
        let g = find(&r, |_| {}).unwrap();
        assert_eq!(g.len(), 1);
        // Shallowest original name stays; the "(1)" copy is always an extra.
        assert_eq!(g[0].keep, c);
        assert_eq!(g[0].copies.len(), 2);
        assert!(g[0].copies.contains(&a) && g[0].copies.contains(&b));
        assert_eq!(g[0].extra_bytes(), 20);
        fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn moving_keeps_one_copy_and_writes_the_list() {
        let r = tmp("move");
        let keep = put(&r, "A/x.nsmp4", b"0123456789");
        let copy = put(&r, "B/x.nsmp4", b"0123456789");
        put(&r, "_repetidos/B/x.nsmp4", b"older"); // name already taken there
        let g = find(&r, |_| {}).unwrap();
        let m = move_copies(&r, &g).unwrap();
        assert_eq!((m.files, m.bytes), (1, 10));
        assert!(keep.exists() && !copy.exists());
        assert_eq!(
            fs::read(r.join("_repetidos/B/x (2).nsmp4")).unwrap(),
            b"0123456789"
        );
        let note = fs::read_to_string(&m.note).unwrap();
        assert!(note.contains("Nada foi apagado") && note.contains("x.nsmp4"));
        // A second search finds nothing left.
        assert!(find(&r, |_| {}).unwrap().is_empty());
        fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn long_files_compare_chunk_by_chunk() {
        let r = tmp("long");
        let mut big = vec![7u8; CHUNK + 10];
        let a = put(&r, "a.npno", &big);
        let b = put(&r, "b.npno", &big);
        *big.last_mut().unwrap() = 8;
        let c = put(&r, "c.npno", &big);
        assert!(same_bytes(&a, &b).unwrap());
        assert!(!same_bytes(&a, &c).unwrap());
        fs::remove_dir_all(&r).unwrap();
    }
}
