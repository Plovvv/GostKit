//! Собирает пакет плагина без внешних инструментов:
//! `target/dist/gostkit/` (для `plugin test`) и `target/dist/gostkit.zip` (для установки).

use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use zip::write::SimpleFileOptions;

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("нет папки плагина")?;
    let target = root.join("target");

    let status = Command::new(env!("CARGO"))
        .current_dir(root)
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "gostkit-plugin",
        ])
        .arg("--target-dir")
        .arg(&target)
        .status()?;
    if !status.success() {
        return Err("плагин не собрался".into());
    }
    let module = fs::read(target.join("wasm32-unknown-unknown/release/gostkit_plugin.wasm"))?;
    let component = wit_component::ComponentEncoder::default()
        .module(&module)?
        .validate(true)
        .encode()?;

    let dist = target.join("dist");
    let package = dist.join("gostkit");
    if package.exists() {
        fs::remove_dir_all(&package)?;
    }
    fs::create_dir_all(package.join("tests"))?;
    let manifest = fs::read(root.join("package/plugin.json"))?;
    fs::write(package.join("plugin.json"), &manifest)?;
    fs::write(package.join("gostkit.wasm"), &component)?;
    for case in fs::read_dir(root.join("package/tests"))? {
        let case = case?;
        fs::copy(case.path(), package.join("tests").join(case.file_name()))?;
    }

    let mut archive = zip::ZipWriter::new(fs::File::create(dist.join("gostkit.zip"))?);
    for (name, data) in [("plugin.json", &manifest), ("gostkit.wasm", &component)] {
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(data)?;
    }
    archive.finish()?;
    println!("{}", dist.display());
    Ok(())
}
