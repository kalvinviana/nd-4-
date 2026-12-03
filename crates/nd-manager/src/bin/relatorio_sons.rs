//! `relatorio-sons`: put it in the sound folder and double-click. It reads every backup and
//! Stage 4 bundle under that folder (or the folder given as the first argument), writes
//! `relatorio-sons.txt` next to them and changes nothing else. Logic: `nd_manager::report`.

use std::io::Read;
use std::path::PathBuf;

fn main() {
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok()?.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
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
