//! `relatorio-sons`: put it in the sound folder and double-click. It reads every backup and
//! Stage 4 bundle under that folder (or the folder given as the first argument), writes
//! `relatorio-sons.txt` next to them and changes nothing else. Logic: `nd_manager::report`.

use std::io::Read;
use std::path::PathBuf;

/// The folder to read: the first argument, else the folder of the program itself (the user
/// copies it into the sound folder and double-clicks it), else the current folder.
fn root_from(arg: Option<PathBuf>, exe: Option<PathBuf>) -> PathBuf {
    arg.or_else(|| exe?.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn main() {
    let root = root_from(
        std::env::args_os().nth(1).map(PathBuf::from),
        std::env::current_exe().ok(),
    );
    println!("Lendo {} ...", root.display());
    let result = nd_manager::report::run(&root, |p| println!("  {}", p.display()));
    match result {
        Ok(text) => {
            let out = root.join("relatorio-sons.txt");
            match std::fs::write(&out, &text) {
                Ok(()) => println!("\nPronto: {}", out.display()),
                Err(e) => println!("\nNão consegui gravar {}: {e}", out.display()),
            }
            if let Some(total) = text.lines().find(|l| l.starts_with("TOTAL")) {
                println!("{total}");
            }
        }
        Err(e) => println!("Erro: {e}"),
    }
    println!("\nAperte Enter para fechar.");
    let _ = std::io::stdin().read(&mut [0u8]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_the_argument_else_the_program_folder() {
        let exe = Some(PathBuf::from("/Users/k/NORD/relatorio-sons.exe"));
        assert_eq!(root_from(None, exe.clone()), PathBuf::from("/Users/k/NORD"));
        assert_eq!(root_from(Some("/x".into()), exe), PathBuf::from("/x"));
        assert_eq!(root_from(None, None), PathBuf::from("."));
    }
}
