//! Проверка новой версии GostKit и обновление.
//!
//! Раз в час запускается планировщиком, спрашивает GitHub не чаще раза в сутки. Если вышла
//! новая версия, показывает окно. После согласия скачивает архив выпуска, сверяет
//! SHA-256, дожидается, пока человек сам закроет SolidCraft (программы не завершает),
//! и запускает новую установку.
//!
//! `--now` проверяет сразу. `--root ПАПКА --release АДРЕС` это пробный запуск: всё внутри
//! папки, описание выпуска берётся с указанного адреса. С `--wait-for ТЕКСТ` проба ещё и ждёт,
//! пока закроются копии SolidCraft, у которых этот текст есть в строке запуска, и открывает
//! SolidCraft снова отдельной копией (её номер в `ПАПКА/reopened.pid`).

#![cfg_attr(windows, windows_subsystem = "windows")]

#[path = "../hidden.rs"]
mod hidden;
#[path = "../running.rs"]
mod running;

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hidden::hidden;
use serde_json::Value;
use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/Plovvv/GostKit/releases/latest";
const DOWNLOADS: &str = "https://github.com/Plovvv/GostKit/releases/download/";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const DAY: u64 = 24 * 60 * 60;
const LIMIT: u64 = 100 * 1024 * 1024;
/// Сколько ждать, пока закроют SolidCraft, прежде чем отложить до завтра.
const WAIT: Duration = Duration::from_secs(8 * 60 * 60);

/// Окно с заголовком, текстом и кнопками. Текст приходит через переменные среды, поэтому
/// в сам сценарий ничего не подставляется. Печатает `yes`, если нажата первая кнопка.
const DIALOG: &str = include_str!("../dialog.ps1");

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// Архив выпуска, тот же, что скачивает человек.
fn asset_name(version: &str) -> String {
    format!("GostKit-{version}-windows.zip")
}

struct Options {
    now: bool,
    root: Option<PathBuf>,
    release: Option<String>,
    wait_for: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Offer {
    version: String,
    url: String,
    sha256: String,
}

fn main() {
    let options = match options() {
        Ok(options) => options,
        Err(_) => std::process::exit(2),
    };
    if run(&options).is_err() {
        std::process::exit(1);
    }
}

fn options() -> Outcome<Options> {
    let mut options = Options {
        now: false,
        root: None,
        release: None,
        wait_for: None,
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--now" => options.now = true,
            "--root" => options.root = Some(args.next().ok_or("--root: нет папки")?.into()),
            "--wait-for" => {
                options.wait_for = Some(args.next().ok_or("--wait-for: нет текста")?);
            }
            "--release" => options.release = Some(args.next().ok_or("--release: нет адреса")?),
            _ => return Err("неизвестный ключ".into()),
        }
    }
    // Чужой адрес выпуска годится только для пробы, иначе им можно подменить обновление.
    if (options.release.is_some() || options.wait_for.is_some()) && options.root.is_none() {
        return Err("--release и --wait-for только вместе с --root".into());
    }
    Ok(options)
}

fn home(options: &Options) -> Outcome<PathBuf> {
    let local = match &options.root {
        Some(root) => std::path::absolute(root)?.join("local"),
        None => env::var_os("LOCALAPPDATA")
            .ok_or("не задана переменная LOCALAPPDATA")?
            .into(),
    };
    Ok(local.join("GostKit"))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.').map(str::parse);
    let version = [
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ];
    parts.next().is_none().then_some(version)
}

/// Новая версия из ответа GitHub. `None`: обновлять нечего или выпуск не годится.
fn offer(release: &[u8], current: &str, downloads: &str) -> Option<Offer> {
    let release: Value = serde_json::from_slice(release).ok()?;
    if release["draft"].as_bool() == Some(true) || release["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = release["tag_name"].as_str()?;
    let found = tag.strip_prefix('v').unwrap_or(tag);
    if version(found)? <= version(current)? {
        return None;
    }
    let asset = release["assets"]
        .as_array()?
        .iter()
        .find(|asset| asset["name"].as_str() == Some(asset_name(found).as_str()))?;
    let url = asset["browser_download_url"].as_str()?;
    let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    (url.starts_with(downloads) && sha256.len() == 64).then(|| Offer {
        version: found.to_string(),
        url: url.to_string(),
        sha256: sha256.to_ascii_lowercase(),
    })
}

fn download(url: &str, file: &Path) -> Outcome {
    let mut curl = Command::new("curl.exe");
    curl.args(["-sSfL", "--max-time", "600", "-A", "GostKit"])
        .args(["--max-filesize", &LIMIT.to_string(), "-o"])
        .arg(file)
        .arg(url);
    if !hidden(&mut curl).status()?.success() {
        return Err("не удалось скачать".into());
    }
    Ok(())
}

fn sha256(file: &Path) -> Outcome<String> {
    Ok(Sha256::digest(fs::read(file)?)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn dialog(options: &Options, text: &str, accept: &str, cancel: &str) -> Outcome<bool> {
    let mut powershell = Command::new("powershell");
    powershell
        .args(["-NoProfile", "-STA", "-Command", DIALOG])
        .env("GOSTKIT_TEXT", text)
        .env("GOSTKIT_ACCEPT", accept)
        .env("GOSTKIT_CANCEL", cancel);
    if options.root.is_none() {
        powershell.env_remove("GOSTKIT_SHOT");
    }
    let output = hidden(&mut powershell).output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim() == "yes")
}

fn run(options: &Options) -> Outcome {
    let home = home(options)?;
    let stamp = home.join("update-check.txt");
    let last: u64 = fs::read_to_string(&stamp)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    if !options.now && now().saturating_sub(last) < DAY {
        return Ok(());
    }
    let work = home.join("update");
    // Остатки прошлого обновления.
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;

    let release = work.join("release.json");
    download(options.release.as_deref().unwrap_or(LATEST), &release)?;
    fs::write(&stamp, now().to_string())?;
    let downloads = if options.release.is_some() {
        "file:///"
    } else {
        DOWNLOADS
    };
    let Some(offer) = offer(&fs::read(release)?, CURRENT, downloads) else {
        return Ok(());
    };

    let text = format!(
        "Вышла новая версия GostKit: {}.\nУ вас {CURRENT}.\n\nВаши фразы и настройки сохранятся.",
        offer.version
    );
    if !dialog(options, &text, "Обновить", "Позже")? {
        return Ok(());
    }
    if let Err(error) = update(options, &home, &work, &offer) {
        dialog(
            options,
            &format!("Обновить GostKit не получилось: {error}\n\nОсталась версия {CURRENT}."),
            "Понятно",
            "",
        )?;
        return Err(error);
    }
    Ok(())
}

fn update(options: &Options, home: &Path, work: &Path, offer: &Offer) -> Outcome {
    let archive = work.join(asset_name(&offer.version));
    download(&offer.url, &archive)?;
    if sha256(&archive)? != offer.sha256 {
        return Err("скачанный файл не совпал с контрольной суммой".into());
    }
    let unpacked = work.join("files");
    fs::create_dir_all(&unpacked)?;
    // tar в Windows 10 и новее читает zip и не пишет вне папки назначения.
    let tar = env::var_os("SystemRoot").map_or_else(
        || PathBuf::from("tar.exe"),
        |root| PathBuf::from(root).join("System32/tar.exe"),
    );
    let mut tar = Command::new(tar);
    tar.arg("-xf").arg(&archive).arg("-C").arg(&unpacked);
    if !hidden(&mut tar).status()?.success() {
        return Err("не удалось распаковать".into());
    }
    let setup = unpacked
        .join(format!("GostKit-{}", offer.version))
        .join("gostkit-setup.exe");

    let folder = fs::read_to_string(home.join("solidcraft.txt")).ok();
    let mut reopen = false;
    // Проба без `--wait-for` на открытые окна не смотрит.
    if options.root.is_none() || options.wait_for.is_some() {
        let open = || {
            running::solidcraft(options.wait_for.as_deref())
                .ok_or("не удалось проверить, закрыт ли SolidCraft")
        };
        if open()? {
            reopen = true;
            if !dialog(
                options,
                "Сохраните работу и закройте SolidCraft.\nОбновление продолжится само.",
                "Хорошо",
                "Отменить",
            )? {
                return Ok(());
            }
            let start = std::time::Instant::now();
            while open()? {
                if start.elapsed() > WAIT {
                    return Err("SolidCraft так и не закрыли".into());
                }
                sleep(Duration::from_secs(3));
            }
        }
    }

    let mut install = Command::new(setup);
    install.arg("--yes");
    // Отказ от настройки ИИ при установке действует и при обновлении.
    if home.join("no-ai.txt").is_file() {
        install.arg("--no-ai");
    }
    if let Some(root) = &options.root {
        install.arg("--root").arg(root);
    }
    if let Some(folder) = &folder {
        install.arg("--solidcraft").arg(folder.trim());
    }
    let output = hidden(&mut install).output()?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stdout);
        let reason = said.lines().rfind(|line| !line.trim().is_empty());
        return Err(reason.unwrap_or("установка не прошла").into());
    }

    if let (true, Some(folder)) = (reopen, &folder) {
        reopen_solidcraft(options, Path::new(folder.trim()))?;
    }
    dialog(
        options,
        &format!("GostKit обновлён до версии {}.", offer.version),
        "Готово",
        "",
    )?;
    Ok(())
}

fn reopen_solidcraft(options: &Options, folder: &Path) -> Outcome {
    let mut solidcraft = Command::new(folder.join("solidcraft.exe"));
    // Задача планировщика работает с пониженным приоритетом, и без этого он достался бы
    // открытой заново программе.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;
        solidcraft.creation_flags(NORMAL_PRIORITY_CLASS);
    }
    let Some(root) = &options.root else {
        solidcraft.spawn()?;
        return Ok(());
    };
    // Проба не должна передать запуск уже открытому окну человека.
    let child = solidcraft.arg("--new-instance").spawn()?;
    fs::write(root.join("reopened.pid"), child.id().to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, url: &str) -> Vec<u8> {
        json!({"tag_name": tag, "assets": [{
            "name": asset_name(tag.trim_start_matches('v')),
            "browser_download_url": url,
            "digest": format!("sha256:{}", "a".repeat(64)),
        }]})
        .to_string()
        .into_bytes()
    }

    #[test]
    fn only_a_newer_release_from_our_repository_is_offered() {
        let url = format!("{DOWNLOADS}v0.10.0/{}", asset_name("0.10.0"));
        let found = offer(&release("v0.10.0", &url), "0.9.0", DOWNLOADS);
        assert_eq!(found.map(|offer| offer.version), Some("0.10.0".into()));
        assert_eq!(offer(&release("v0.9.0", &url), "0.9.0", DOWNLOADS), None);
        assert_eq!(offer(&release("latest", &url), "0.9.0", DOWNLOADS), None);
        let other = format!("https://example.com/{}", asset_name("1.0.0"));
        assert_eq!(offer(&release("v1.0.0", &other), "0.9.0", DOWNLOADS), None);
    }

    #[test]
    fn plugin_and_updater_have_one_version() {
        let manifest: Value = serde_json::from_str(include_str!(
            "../../../gost-solidcraft/plugin/package/plugin.json"
        ))
        .unwrap_or_default();
        assert_eq!(manifest["version"].as_str(), Some(CURRENT));
        assert!(
            include_str!("../../../gost-solidcraft/plugin/Cargo.toml")
                .contains(&format!("\nversion = \"{CURRENT}\""))
        );
    }
}
