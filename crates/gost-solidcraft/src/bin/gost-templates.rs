//! Записывает шаблоны чертежей ГОСТ в папку: `cargo run --bin gost-templates -- <папка>`.

use gost_solidcraft::template::{all, file_name, template};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let folder = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .unwrap_or_else(|| "templates".into()),
    );
    std::fs::create_dir_all(&folder)?;
    for (paper, kind) in all() {
        let file = folder.join(format!("{}.json", file_name(paper, kind)));
        let text = serde_json::to_string_pretty(&template(paper, kind))? + "\n";
        std::fs::write(&file, text)?;
        println!("{}", file.display());
    }
    Ok(())
}
