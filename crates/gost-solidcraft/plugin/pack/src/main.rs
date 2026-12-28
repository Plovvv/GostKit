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
        .env("CARGO_ENCODED_RUSTFLAGS", rustflags(root, &[]))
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

    // Значки команд и картинки окна «Что делает команда»: пути записаны в манифесте.
    let mut pictures = Vec::new();
    for folder in ["icons", "help"] {
        fs::create_dir_all(package.join(folder))?;
        for file in fs::read_dir(root.join("package").join(folder))? {
            let file = file?;
            let name = file.file_name().to_string_lossy().into_owned();
            let data = fs::read(file.path())?;
            fs::write(package.join(folder).join(&name), &data)?;
            pictures.push((format!("{folder}/{name}"), data));
        }
    }
    pictures.sort();

    let mut archive = zip::ZipWriter::new(fs::File::create(dist.join("gostkit.zip"))?);
    for (name, data) in [("plugin.json", &manifest), ("gostkit.wasm", &component)] {
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(data)?;
    }
    for (name, data) in &pictures {
        archive.start_file(name.as_str(), SimpleFileOptions::default())?;
        archive.write_all(data)?;
    }
    archive.finish()?;
    if cfg!(windows) {
        setup(root, &dist, &manifest)?;
    }
    println!("{}", dist.display());
    Ok(())
}

/// Пути сборки попадают в готовые файлы вместе с именем пользователя: заменяем их на общие.
fn rustflags(root: &Path, extra: &[&str]) -> String {
    let repo = root.join("../../..");
    let repo = std::path::absolute(&repo).unwrap_or(repo);
    let mut flags: Vec<String> = extra.iter().map(|flag| flag.to_string()).collect();
    flags.push(format!("--remap-path-prefix={}=gostkit", repo.display()));
    for (variable, name) in [("CARGO_HOME", "cargo"), ("RUSTUP_HOME", "rustup")] {
        if let Ok(path) = std::env::var(variable) {
            flags.push(format!("--remap-path-prefix={path}={name}"));
        }
    }
    for variable in ["USERPROFILE", "HOME"] {
        if let Ok(path) = std::env::var(variable) {
            // Первым: rustc берёт последнюю подходящую замену.
            flags.insert(extra.len(), format!("--remap-path-prefix={path}=home"));
        }
    }
    flags.join("\x1f")
}

/// Папка `target/dist/GostKit-setup/` (программа установки для Windows и всё, что она ставит)
/// и архив `target/dist/GostKit-ВЕРСИЯ-windows.zip`, который скачивает человек.
fn setup(root: &Path, dist: &Path, manifest: &[u8]) -> Result<(), Box<dyn Error>> {
    let repo = root.join("../../..");
    let target = root.join("target/setup");
    let status = Command::new(env!("CARGO"))
        .current_dir(&repo)
        .args(["build", "--release", "-p", "gost-setup", "--target-dir"])
        .arg(&target)
        // Программе не нужна установленная библиотека Visual C++.
        .env(
            "CARGO_ENCODED_RUSTFLAGS",
            rustflags(root, &["-Ctarget-feature=+crt-static"]),
        )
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
    for (from, to) in [
        ("LICENSE", "LICENSE"),
        ("LICENSE-MIT", "LICENSE-MIT"),
        ("LICENSE-APACHE", "LICENSE-APACHE"),
        (
            "crates/gost-solidcraft/plugin/THIRD_PARTY_NOTICES.md",
            "THIRD_PARTY_NOTICES.md",
        ),
        ("docs/ПРОЧТИ.txt", "ПРОЧТИ.txt"),
    ] {
        fs::copy(repo.join(from), out.join(to))?;
    }
    let manifest: serde_json::Value = serde_json::from_slice(manifest)?;
    let version = manifest["version"]
        .as_str()
        .ok_or("в plugin.json нет версии")?;
    let file = fs::File::create(dist.join(format!("GostKit-{version}-windows.zip")))?;
    let mut archive = zip::ZipWriter::new(file);
    pack_folder(&mut archive, &out, &format!("GostKit-{version}"))?;
    archive.finish()?;
    Ok(())
}

/// Кладёт папку в архив под именем `prefix`, файлы по алфавиту.
fn pack_folder(
    archive: &mut zip::ZipWriter<fs::File>,
    folder: &Path,
    prefix: &str,
) -> Result<(), Box<dyn Error>> {
    let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            pack_folder(archive, &entry.path(), &name)?;
        } else {
            archive.start_file(name, SimpleFileOptions::default())?;
            archive.write_all(&fs::read(entry.path())?)?;
        }
    }
    Ok(())
}
