//! Tests of `save.rs`.
use super::*;
use crate::library::fixtures::{archive, base, bundle, program};
use nord_core::cbin::{SoundFolder, SoundKind};

fn names(edits: &[EntryEdit]) -> Vec<String> {
    edits
        .iter()
        .map(|e| match e {
            EntryEdit::Put { name, .. } => format!("+{name}"),
            EntryEdit::Remove { name } => format!("-{name}"),
        })
        .collect()
}

#[test]
fn an_unchanged_plan_writes_nothing() {
    let libs = vec![base()];
    let (e, s) = edits(&Plan::new(0, &libs[0]), &libs, None).unwrap();
    assert!(e.is_empty());
    assert_eq!(
        s,
        SaveSummary {
            usage: Usage {
                piano: 7,
                sample: 0
            },
            ..Default::default()
        },
        "only the memory the base already uses"
    );
}

#[test]
fn a_bundle_program_brings_its_piano_and_sample_into_the_backup() {
    let libs = vec![base(), bundle()];
    let mut plan = Plan::new(0, &libs[0]);
    plan.place((1, 0), 1, "Program/Bank G/Lo-Fi.ns4p", "Lo-Fi");
    let (e, s) = edits(&plan, &libs, None).unwrap();
    assert_eq!(
        names(&e),
        vec![
            "+Program/Bank B/Lo-Fi.ns4p",
            "+Piano/Electric/EP Y.npno",
            "+Samp Lib/Samp Lib/Pad Z.nsmp4"
        ]
    );
    assert_eq!(s.programs, 1);
    assert_eq!(s.sound_bytes, 4 + 5);
    assert_eq!(s.sounds_missing, 0);
    // The program is re-headed to its new slot.
    let EntryEdit::Put { data, .. } = &e[0] else {
        panic!()
    };
    let f = CbinFile::parse(data).unwrap();
    assert_eq!((f.header.bank_index, f.header.location_index), (1, 0));
    assert!(f.checksum_ok());
}

#[test]
fn sounds_the_base_has_are_not_copied_and_missing_ones_are_counted() {
    // Uses `Grand X` (in the base) and `Gone` (nowhere).
    let p = program(2, 0, Some("Grand X"), Some("Gone"));
    let src = crate::library::Library::from_bytes("src", archive(&[("Program/Bank C/P.ns4p", &p)]))
        .unwrap();
    let libs = vec![base(), src];
    let mut plan = Plan::new(0, &libs[0]);
    plan.place((2, 0), 1, "Program/Bank C/P.ns4p", "P");
    plan.place((2, 1), 1, "Program/Bank C/P.ns4p", "P copy");
    let (e, s) = edits(&plan, &libs, None).unwrap();
    assert_eq!(e.len(), 2, "two programs, no sound entry");
    assert_eq!(s.sounds_missing, 2);
    assert!(s.sounds_added.is_empty());
}

#[test]
fn rename_move_and_clear_inside_the_base_become_puts_and_removes() {
    let libs = vec![base()];
    let mut plan = Plan::new(0, &libs[0]);
    plan.rename((0, 0), "Warm Pad");
    plan.clear((0, 1));
    let (e, s) = edits(&plan, &libs, None).unwrap();
    assert_eq!(
        names(&e),
        vec![
            "+Program/Bank A/Warm Pad.ns4p",
            "-Program/Bank A/Bright.ns4p",
            "-Program/Bank A/Warm.ns4p"
        ]
    );
    assert_eq!((s.programs, s.cleared), (1, 1));
}

#[test]
fn save_writes_a_backup_that_reopens_with_the_new_program() {
    let dir = std::env::temp_dir().join(format!("ndm-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base_path = dir.join("base.ns4b");
    let p0 = program(0, 0, None, None);
    std::fs::write(&base_path, archive(&[("Program/Bank A/One.ns4p", &p0)])).unwrap();
    let libs = vec![crate::library::Library::open(&base_path).unwrap(), bundle()];
    let mut plan = Plan::new(0, &libs[0]);
    plan.place((0, 1), 1, "Program/Bank G/Lo-Fi.ns4p", "Lo-Fi");
    let out = dir.join("out.ns4b");
    let s = save(&plan, &libs, None, &out).unwrap();
    assert_eq!(s.sounds_added.len(), 2);
    let back = crate::library::Library::open(&out).unwrap();
    let progs: Vec<_> = back
        .programs
        .iter()
        .map(|p| (p.name.as_str(), p.loc))
        .collect();
    assert_eq!(progs, vec![("One", 0), ("Lo-Fi", 1)]);
    assert_eq!(back.programs[1].missing_sounds, 0, "its sounds came along");
    // Saving onto the base itself is refused.
    assert!(save(&plan, &libs, None, &base_path).is_err());
    // An in-memory base cannot be saved.
    let mem = vec![base()];
    assert!(save(&Plan::new(0, &mem[0]), &mem, None, &out).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

/// A sound folder in a temp dir: `Strings/Pad Z.nsmp4` (5 bytes) and `Grand Piano/Grand X.npno`.
fn sound_folder(tag: &str) -> (std::path::PathBuf, SoundFolder) {
    let root = std::env::temp_dir().join(format!("ndm-sf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, data) in [
        ("Strings/Pad Z.nsmp4", &b"pad-z"[..]),
        ("Grand Piano/Grand X.npno", b"grand-x"),
    ] {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
    let f = SoundFolder::scan(&root).unwrap();
    (root, f)
}

#[test]
fn a_sound_no_library_holds_is_fetched_from_the_sound_folder() {
    // The program uses sample `Pad Z`, which only the folder has.
    let p = program(2, 0, None, Some("Pad Z"));
    let src = crate::library::Library::from_bytes("src", archive(&[("Program/Bank C/P.ns4p", &p)]))
        .unwrap();
    let libs = vec![base(), src];
    let mut plan = Plan::new(0, &libs[0]);
    plan.place((2, 0), 1, "Program/Bank C/P.ns4p", "P");

    let (_, without) = edits(&plan, &libs, None).unwrap();
    assert_eq!(without.sounds_missing, 1);

    let (root, folder) = sound_folder("auto");
    let pv = preview(&plan, &libs, Some(&folder)).unwrap();
    assert_eq!(pv.missing, 0);
    assert_eq!(pv.auto.len(), 1);
    assert_eq!(pv.auto[0].dest, "Samp Lib/Strings/Pad Z.nsmp4");
    assert_eq!(
        pv.usage,
        Usage {
            piano: 7,
            sample: 5
        }
    );
    let (e, s) = edits(&plan, &libs, Some(&folder)).unwrap();
    assert_eq!(names(&e).last().unwrap(), "+Samp Lib/Strings/Pad Z.nsmp4");
    assert_eq!((s.sounds_missing, s.sound_bytes), (0, 5));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn sounds_the_user_adds_and_removes_are_written_and_counted() {
    let (root, folder) = sound_folder("user");
    let libs = vec![base()];
    let mut plan = Plan::new(0, &libs[0]);
    plan.sounds
        .removed
        .insert("Piano/Grand/Grand X.npno".into());
    let pad = folder.sounds.iter().find(|s| s.stem == "Pad Z").unwrap();
    plan.sounds
        .add(SoundKind::Sample, &pad.category, pad.path.clone());

    let (e, s) = edits(&plan, &libs, Some(&folder)).unwrap();
    assert_eq!(
        names(&e),
        vec!["-Piano/Grand/Grand X.npno", "+Samp Lib/Strings/Pad Z.nsmp4"]
    );
    assert_eq!((s.sounds_removed, s.sounds_added.len()), (1, 1));
    assert_eq!(
        s.usage,
        Usage {
            piano: 0,
            sample: 5
        }
    );

    // A placed program needing the removed piano takes it from the folder again.
    let p = program(1, 0, Some("Grand X"), None);
    let mut libs = libs;
    libs.push(
        crate::library::Library::from_bytes("src", archive(&[("Program/Bank B/G.ns4p", &p)]))
            .unwrap(),
    );
    plan.place((1, 0), 1, "Program/Bank B/G.ns4p", "G");
    let pv = preview(&plan, &libs, Some(&folder)).unwrap();
    assert_eq!(pv.auto[0].dest, "Piano/Grand Piano/Grand X.npno");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_backup_that_does_not_fit_the_instrument_is_refused_before_reading_sounds() {
    let dir = std::env::temp_dir().join(format!("ndm-big-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let base_path = dir.join("base.ns4b");
    std::fs::write(
        &base_path,
        archive(&[("Program/Bank A/One.ns4p", &program(0, 0, None, None))]),
    )
    .unwrap();
    // A sparse 1.5 GB sample: over the 1 GB sample memory, never read.
    let big = dir.join("Huge.nsmp4");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(3 * crate::sounds::SAMPLE_MEMORY / 2)
        .unwrap();
    let libs = vec![crate::library::Library::open(&base_path).unwrap()];
    let mut plan = Plan::new(0, &libs[0]);
    plan.sounds.add(SoundKind::Sample, "X", big);
    let err = save(&plan, &libs, None, &dir.join("out.ns4b")).unwrap_err();
    assert!(err.starts_with("Não cabe no teclado"), "{err}");
    assert!(err.contains("samples: 1.50 GB de 1.00 GB"), "{err}");
    assert!(!dir.join("out.ns4b").exists());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_program_made_with_another_version_takes_the_closest_folder_sound() {
    let root = std::env::temp_dir().join(format!("ndm-close-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Pads")).unwrap();
    std::fs::write(root.join("Pads/Pad Q 4.2.nsmp4"), b"pad-q").unwrap();
    let folder = SoundFolder::scan(&root).unwrap();
    let p = program(2, 0, None, Some("Pad Q 4.1"));
    let src = crate::library::Library::from_bytes("src", archive(&[("Program/Bank C/P.ns4p", &p)]))
        .unwrap();
    let libs = vec![base(), src];
    let mut plan = Plan::new(0, &libs[0]);
    plan.place((2, 0), 1, "Program/Bank C/P.ns4p", "P");
    let pv = preview(&plan, &libs, Some(&folder)).unwrap();
    assert_eq!(pv.missing, 0);
    assert_eq!(pv.auto[0].dest, "Samp Lib/Pads/Pad Q 4.2.nsmp4");
    std::fs::remove_dir_all(&root).ok();
}
