# Library Manager ("Gerenciador ND")

Offline sound library manager for Nord Stage 4 backups. It works without the instrument: it
never talks USB, it only reads and writes archive files. Crate `crates/nd-manager`, binary
`gerenciador-nd` (Portuguese UI).

## 1. Inputs

| File | Role |
|---|---|
| `.ns4b` | The first one opened is the **base**: its banks are the ones being organized |
| `.ns4pbundle` and the other Nord bundles (`.ns3fb`, `.np4pbundle`, ...) | Sources: their programs can be placed into the base; their pianos and samples come along |

All are `ZIP_STORED` PKZIP archives ([cbin-and-presets.md](cbin-and-presets.md) sections 2, 2.3). `library.rs` lists every `.ns4p` with its header slot and resolves the pianos (`.npno`) and samples (`.nsmp4`) it uses through the name hashes in the program (`piano.layer_*.name_hash`, synth layers in Sample mode `sample_id`; section 4.1), exactly as the emulator does.

## 2. Operations (`plan.rs`)

The base banks (`A..H` x `0..63`; slot label `A:11`..`H:88` = bank, page `loc/8+1`, position `loc%8+1`, as `nord-gui` `ProgLoc`) are copied into a `Plan`. Place (from any open library), swap / move, rename and clear only change the plan in memory. `Plan::changes` is the diff against the base.

## 3. Save (`save.rs`)

`save` writes a **new** `.ns4b` (never the base itself) through `rewrite_backup_file`: untouched entries are copied byte for byte, changed slots become `store_edits` puts and removes (section 5.5), and for each program placed from another library the pianos and samples the base lacks (by hash) are added. Their path is kept when it already lies under `Piano/` or `Samp Lib/`, else they go to `Piano/Imported/` or `Samp Lib/Imported/` (ASSUMED: the instrument resolves sounds by stem hash, not folder; confirm by restoring on hardware). Sounds no open library holds are counted and reported; the program is still written.

Limits: sound data being added is held in memory during the save; the writer refuses ZIP64 output (archive over 4 GB, section 5.5). Live slots and the Organ / Piano / Synth preset banks are not edited yet.

## 4. Export bundle (`bundle.rs`)

Chosen programs (any library) are written as a `.ns4pbundle`: programs at `A:11, A:12, ...` in pick order under `Program/Bank <letter>/<name>.ns4p` (` (2)` on a name clash), their sounds, and a `meta.xml` `<bundle version="1" product="46" product_version="166" content_version="0" source="-1">` with one `<file name depCnt dep<n>>` line per program, the shape of the Nord bundles in section 2.3. ASSUMED: Nord Sound Manager accepts this manifest; confirm by dragging an exported bundle into it.

## 5. Tests

`cargo test -p nd-manager`: in-memory backup and bundle fixtures (`library.rs` `fixtures`) cover listing and sound resolution, every plan operation, the save edits (sound copy, re-headed slot, valid checksum, rename / clear), a save to disk that reopens with the placed program and its sounds, and the bundle layout and manifest.

## 5a. Sound folder and instrument memory (both front ends)

The user's own collection of loose `.npno` / `.nsmp4` files is indexed by `nord_core::cbin::sound_folder` (`SoundFolder::scan`: recursive, depth <= 8, category = first folder below the root, lookup by the stem name hash with the archive rule `nord_name_hash_matches`). The chosen folder is stored once in `config.json` as `sound_folder` (`user_config::saved_sound_folder`) and read by both programs.

| Front end | Use of the folder |
|---|---|
| Emulator (`nord-gui/src/library/sound_folder.rs`, `catalog_folder.rs`, `packs.rs`) | The folder behaves as if installed on the instrument. Its pianos join the PIANO SELECT list under the type their own CBIN header names (`bank_index` @ 12, position @ 14), its samples join the Synth sample pages under `Samp Lib/<first folder>/`, each stem once (an open bank's copy wins); they are read from disk when picked. At start-up (and when a folder is chosen) the folder's first `.ns4b` opens as the primary bank when none is open and every `.ns4pbundle` becomes read-only **pack banks** after `H`: programs in archive-path order from `I:11`, 64 per bank, up to `Z` (`store::MAX_BANKS` = 26; Organize, Import and Export stay on `A`..`H`; STORE into a pack bank shows `Pack bank: read-only`). The "Sound folder (N)" tab lists the folder by category; a program whose sounds no bank holds takes them from the folder (`folder_refs`, `FolderRefs::fill`), so `Piano not found` / `Sample not found` is raised only when the folder lacks them too. No memory limit applies. On Windows the emulator is a window application (no console); start-up messages go to `app.log`. |
| Manager (`sounds.rs`, `sounds_ui.rs`, `save::preview`) | "Sons do teclado" tab: what the saved backup will hold (kept base sounds, sounds added from the folder, sounds copied automatically for placed programs, first from the program's own library, else from the folder) against the instrument memory, and the folder to add from. Folder sounds are written as `Piano/<category>/<file>` / `Samp Lib/<category>/<file>`. `save` refuses a backup over either memory before reading any sound data. |

Closest match (`cbin/sound_names.rs`, `SoundFolder::find_close`): a program stores only the name hash of the sound it was made with. Nord Sound Manager maps missing pianos "to pianos with the same name, regardless of version or size"; both front ends do the same offline. Each folder stem is parsed as `<prefix> <size> <version>` (sizes `Sml Med Lrg XL`, also glued `XL5.3`, or no size with two spaces), every other spelling (versions `1.0..7.20`, every size for pianos, none for samples) is hashed, and an unmatched program hash takes the best file: same size as the spelling it matched, then newest version, then largest size. Exact names always win. Scan of a 639-file folder with this index: 0.19 s (release, `relatorio-sons`).

Report (`report.rs`, binary `relatorio-sons`): run inside the user's sound folder, it reads every `.ns4b` / `.ns4pbundle` there and writes `relatorio-sons.txt`: per library, how many program sounds are in the library itself, in the folder by exact name, by closest size / version, or nowhere, with the close pairs and the missing hashes. Read-only; lets multi-gigabyte libraries be measured without copying them.

Instrument memory (`sounds.rs`): pianos `PIANO_MEMORY` = 2 GiB, samples `SAMPLE_MEMORY` = 1 GiB. The 2 GB / 1 GB figures are the Nord Stage 4 spec sheet; ASSUMED: binary units and file size = memory used (confirm against the memory Nord Sound Manager shows).

After a save the base file is unchanged, so the changes stay pending against it and a second save writes them all again.

## 7. Single window (`nd_manager::ui`, `nord-gui/src/shell.rs`)

The manager screens live in the library (`nd_manager::ui::ManagerUi`, feature `app`) and draw
inside any `egui::Ui` (`show(ui, page)`, panels with `show_inside`). Two front ends use them:

| Front end | Pages |
|---|---|
| `gerenciador-nd` | its own switch: Programas, Sons do teclado, Relatório |
| `nd-matrix-1` bar pills | `TOCAR` (the panel, 2D or 3D, with sound), `BANCOS` (Programas), `TECLADO` (Sons do teclado), `RELATÓRIO` (Relatório); `CONFIGURAÇÕES` is the settings screen ([settings.md](settings.md)) |

In `nd-matrix-1` the manager is created on the first manager screen and opens the backups the
emulator plays from (`BackupLibraryState::bank_paths`). Files dropped on a manager screen open in
the manager, on `TOCAR` in the emulator. The 3D pointer mapping is dropped while a manager screen
is shown (`panel3d::forget`). `--screen tocar|bancos|teclado|relatorio` opens on a screen.

## 8. Report and identical copies (`report.rs`, `duplicates.rs`, `ui/report.rs`)

The Relatório page runs the sound report of `report::run` on the sound folder (the same text as
`relatorio-sons`, saved on request as `relatorio-sons.txt`) and finds byte-identical copies:

| Step | Rule |
|---|---|
| Files compared | `.npno`, `.nsmp4`, `.nsmp3`, `.ns4p`, `.ns4b`, `.ns4pbundle` under the folder, `_repetidos/` skipped |
| Identical | equal size, then equal bytes (1 MiB chunks); only same-size files are read |
| Copy that stays | no copy marker (`" (1)"`, `" - Copia"`, `" copy"`), then the shallowest, shortest path, then by name |
| Move | each extra copy to `_repetidos/<same relative path>` (`" (2)"` when taken), then `_repetidos/LEIA-ME.txt` lists origin, destination and the copy that stayed. Nothing is deleted. |

The folder is re-indexed after a move. Tests: `duplicates.rs` (markers, grouping, keep rule,
move and list, chunked compare), `ui/report.rs` (summary, background job).

## 6. Not done

Programs of other instruments (`.ns3f`, `.np4p`, `.nw2p`, ...) are not converted; Sample Library 3 (`.nsmp3`) is not converted. Both need their formats decoded first.
