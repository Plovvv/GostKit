//! Открыт ли SolidCraft. Окно пишет настройки при выходе, копии без окна (`mcp`, `--cli`) нет.

use std::process::Command;

/// `marker` оставляет только копии, в строке запуска которых он есть (проба обновления не должна
/// смотреть на чужие окна). `None`: проверить не удалось.
pub fn solidcraft(marker: Option<&str>) -> Option<bool> {
    let mut powershell = Command::new("powershell");
    powershell
        .args(["-NoProfile", "-Command"])
        .arg("Get-CimInstance Win32_Process -Filter \"Name='solidcraft.exe'\" | ForEach-Object CommandLine");
    let list = crate::hidden(&mut powershell).output().ok()?;
    list.status.success().then(|| {
        String::from_utf8_lossy(&list.stdout).lines().any(|line| {
            !line.trim().is_empty()
                && !line.contains("--cli")
                && marker.is_none_or(|marker| line.contains(marker))
        })
    })
}
