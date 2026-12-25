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
    if cfg!(windows) {
        setup(root, &dist)?;
    }
    println!("{}", dist.display());
    Ok(())
}

/// Папка `target/dist/GostKit-setup/`: программа установки для Windows и всё, что она ставит.
fn setup(root: &Path, dist: &Path) -> Result<(), Box<dyn Error>> {
    let repo = root.join("../../..");
    let target = root.join("target/setup");
    let status = Command::new(env!("CARGO"))
        .current_dir(&repo)
        .args(["build", "--release", "-p", "gost-setup", "--target-dir"])
        .arg(&target)
        // Программе не нужна установленная библиотека Visual C++.
        .env("RUSTFLAGS", "-C target-feature=+crt-static")
        .status()?;
    if !status.success() {
        return Err("программа установки не собралась".into());
    }
    let out = dist.join("GostKit-setup");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    fs::create_dir_all(out.join("templates"))?;
    fs::create_dir_all(out.join("fonts"))?;
    fs::copy(
        target.join("release/gostkit-setup.exe"),
        out.join("gostkit-setup.exe"),
    )?;
    fs::copy(
        target.join("release/gostkit-update.exe"),
        out.join("gostkit-update.exe"),
    )?;
    fs::copy(dist.join("gostkit.zip"), out.join("gostkit.zip"))?;
    for name in ["GostKitTypeA75-Regular.ttf", "OFL.txt"] {
        fs::copy(repo.join("fonts").join(name), out.join("fonts").join(name))?;
    }
    for entry in fs::read_dir(repo.join("templates"))? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with("gost-") {
            fs::copy(entry.path(), out.join("templates").join(entry.file_name()))?;
        }
    }
    // Этот архив скачивает обновление, файлы лежат в нём без общей папки.
    let mut archive = zip::ZipWriter::new(fs::File::create(dist.join("GostKit-setup.zip"))?);
    add(&mut archive, &out, "")?;
    archive.finish()?;
    Ok(())
}

fn add(
    archive: &mut zip::ZipWriter<fs::File>,
    folder: &Path,
    prefix: &str,
) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            add(archive, &entry.path(), &format!("{name}/"))?;
        } else {
            archive.start_file(name, SimpleFileOptions::default())?;
            archive.write_all(&fs::read(entry.path())?)?;
        }
    }
    Ok(())
}
