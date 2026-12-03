//! Sound report of a user's folder: for every program of every backup (`.ns4b`) and Stage 4
//! bundle (`.ns4pbundle`) under the folder, where each piano and sample it uses is found — in its
//! own library, in the loose sound files by exact name, by the closest size / version
//! (`SoundFolder::find_close`), or nowhere. Read-only: nothing on disk changes. Run on the user's
//! machine by the `relatorio-sons` binary, so multi-gigabyte libraries never leave it.

use crate::library::{Library, SoundHashes};
use nord_core::cbin::{Match, SoundFolder, SoundKind};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Extensions read as program libraries.
pub const LIBRARY_EXTS: [&str; 2] = ["ns4b", "ns4pbundle"];

/// Counts of the sounds programs use, by where they were found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub programs: usize,
    pub refs: usize,
    pub in_library: usize,
    pub exact: usize,
    pub close: usize,
    pub missing: usize,
}

impl Counts {
    fn add(&mut self, o: &Counts) {
        self.programs += o.programs;
        self.refs += o.refs;
        self.in_library += o.in_library;
        self.exact += o.exact;
        self.close += o.close;
        self.missing += o.missing;
    }
}

/// Result for one library file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryReport {
    pub path: PathBuf,
    pub counts: Counts,
    /// `program -> folder file` for every close match.
    pub close: Vec<(String, String)>,
    /// `(program, "piano"|"sample", hash)` for every sound found nowhere.
    pub missing: Vec<(String, &'static str, u32)>,
    pub error: Option<String>,
}

/// Every library file under `root` (depth <= 8), sorted.
pub fn find_libraries(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if depth < 8 {
                    walk(&p, depth + 1, out);
                }
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| LIBRARY_EXTS.iter().any(|l| l.eq_ignore_ascii_case(x)))
            {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out.sort();
    out
}

/// Where the sounds of every program of `lib` are found.
pub fn analyze_library(lib: &Library, folder: &SoundFolder) -> LibraryReport {
    let mut r = LibraryReport {
        path: lib.path().map(Path::to_path_buf).unwrap_or_default(),
        ..Default::default()
    };
    for p in &lib.programs {
        let Ok(bytes) = lib.read(&p.entry) else {
            continue;
        };
        r.counts.programs += 1;
        let h = SoundHashes::of_bytes(&bytes);
        let wanted = h
            .pianos
            .iter()
            .map(|&x| (SoundKind::Piano, x))
            .chain(h.samples.iter().map(|&x| (SoundKind::Sample, x)));
        for (kind, hash) in wanted {
            r.counts.refs += 1;
            let in_lib = match kind {
                SoundKind::Piano => lib.piano_entry(hash),
                SoundKind::Sample => lib.sample_entry(hash),
            };
            if in_lib.is_some() {
                r.counts.in_library += 1;
                continue;
            }
            match folder.find_close(kind, hash) {
                Some((_, Match::Exact)) => r.counts.exact += 1,
                Some((s, Match::Close)) => {
                    r.counts.close += 1;
                    r.close.push((p.name.clone(), s.stem.clone()));
                }
                None => {
                    r.counts.missing += 1;
                    let k = if kind == SoundKind::Piano {
                        "piano"
                    } else {
                        "sample"
                    };
                    r.missing.push((p.name.clone(), k, hash));
                }
            }
        }
    }
    r
}

/// The whole report as text (Portuguese, for the user; hashes in hex for the developer).
pub fn render(folder: &SoundFolder, reports: &[LibraryReport]) -> String {
    let mut t = String::new();
    let (np, bp) = folder.total(SoundKind::Piano);
    let (ns, bs) = folder.total(SoundKind::Sample);
    let _ = writeln!(t, "RELATÓRIO DE SONS — {}", folder.root.display());
    let _ = writeln!(
        t,
        "Pasta: {np} pianos ({:.2} GB), {ns} samples ({:.2} GB)\n",
        bp as f64 / 1e9,
        bs as f64 / 1e9
    );
    let mut total = Counts::default();
    for r in reports {
        total.add(&r.counts);
        let c = &r.counts;
        let _ = writeln!(t, "== {}", r.path.display());
        if let Some(e) = &r.error {
            let _ = writeln!(t, "   erro: {e}\n");
            continue;
        }
        let _ = writeln!(
            t,
            "   {} programas, {} sons usados: {} no próprio arquivo, {} na pasta (nome exato), {} na pasta (versão/tamanho diferente), {} não encontrados\n",
            c.programs, c.refs, c.in_library, c.exact, c.close, c.missing
        );
    }
    let _ = writeln!(
        t,
        "TOTAL: {} programas, {} sons usados: {} no próprio arquivo, {} exato na pasta, {} versão/tamanho diferente, {} não encontrados\n",
        total.programs, total.refs, total.in_library, total.exact, total.close, total.missing
    );
    let _ = writeln!(
        t,
        "--- Ligados por versão/tamanho diferente (programa -> arquivo da pasta)"
    );
    for r in reports {
        for (prog, file) in &r.close {
            let _ = writeln!(t, "{} | {prog} -> {file}", label(&r.path));
        }
    }
    let _ = writeln!(t, "\n--- Não encontrados (programa, tipo, código)");
    for r in reports {
        for (prog, kind, hash) in &r.missing {
            let _ = writeln!(t, "{} | {prog} | {kind} | {hash:08x}", label(&r.path));
        }
    }
    t
}

fn label(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Scans `root`, analyzes every library under it and returns the report text. `progress` is
/// called with each library path before it is read.
pub fn run(root: &Path, mut progress: impl FnMut(&Path)) -> Result<String, String> {
    let folder = SoundFolder::scan(root)?;
    let mut reports = Vec::new();
    for path in find_libraries(root) {
        progress(&path);
        match Library::open(&path) {
            Ok(lib) => reports.push(analyze_library(&lib, &folder)),
            Err(e) => reports.push(LibraryReport {
                path,
                error: Some(e),
                ..Default::default()
            }),
        }
    }
    Ok(render(&folder, &reports))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::{archive, program};

    #[test]
    fn every_sound_is_counted_where_it_is_found() {
        let root = std::env::temp_dir().join(format!("ndm-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Grand Piano")).unwrap();
        std::fs::create_dir_all(root.join("bundle")).unwrap();
        std::fs::write(root.join("Grand Piano/Royal Lrg 6.1.npno"), b"r").unwrap();
        std::fs::write(root.join("Grand Piano/Exact 6.0.npno"), b"e").unwrap();
        // In-library piano, exact folder piano, close folder piano, missing sample.
        let a = program(0, 0, Some("Own 6.0"), None);
        let b = program(0, 1, Some("Exact 6.0"), Some("Nowhere 4.1"));
        let c = program(0, 2, Some("Royal Lrg 5.3"), None);
        let bytes = archive(&[
            ("Program/Bank A/A.ns4p", &a),
            ("Program/Bank A/B.ns4p", &b),
            ("Program/Bank A/C.ns4p", &c),
            ("Piano/Grand/Own 6.0.npno", b"o"),
        ]);
        std::fs::write(root.join("bundle/Pack.ns4pbundle"), bytes).unwrap();
        std::fs::write(root.join("bundle/broken.ns4b"), b"not a zip").unwrap();

        assert_eq!(find_libraries(&root).len(), 2);
        let mut seen = 0;
        let text = run(&root, |_| seen += 1).unwrap();
        assert_eq!(seen, 2);
        assert!(text.contains("Pasta: 2 pianos"), "{text}");
        assert!(
            text.contains("3 programas, 4 sons usados: 1 no próprio arquivo, 1 na pasta (nome exato), 1 na pasta (versão/tamanho diferente), 1 não encontrados"),
            "{text}"
        );
        assert!(
            text.contains("Pack.ns4pbundle | C -> Royal Lrg 6.1"),
            "{text}"
        );
        let nowhere = format!("{:08x}", nord_core::cbin::nord_name_hash("Nowhere 4.1"));
        assert!(
            text.contains(&format!("Pack.ns4pbundle | B | sample | {nowhere}")),
            "{text}"
        );
        assert!(text.contains("broken.ns4b\n   erro:"), "{text}");
        std::fs::remove_dir_all(&root).ok();
    }
}
