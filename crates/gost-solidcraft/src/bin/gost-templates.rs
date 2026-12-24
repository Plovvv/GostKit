//! Записывает шаблоны чертежей ГОСТ в папку: `cargo run --bin gost-templates -- <папка>`.

use gost_solidcraft::template::{PAPERS, template};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let folder = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .unwrap_or_else(|| "templates".into()),
    );
    std::fs::create_dir_all(&folder)?;
    for paper in PAPERS {
        let file = folder.join(format!("gost-{}.json", paper.code));
        let text = serde_json::to_string_pretty(&template(paper))? + "\n";
        std::fs::write(&file, text)?;
        println!("{}", file.display());
    }
    Ok(())
}
