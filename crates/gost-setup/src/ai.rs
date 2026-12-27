//! Настройка ИИ-программ: доступ к шаблонам GostKit в их настройках MCP и инструкция для ИИ.
//!
//! Саму связь с SolidCraft (сервер `solidcraft`) записывает его команда `mcp setup`. Здесь к ней
//! только добавляется `--allow-path` с папкой шаблонов. Остальное в настройках не меняется.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const FLAG: &str = "--allow-path";
const SERVERS: [&str; 2] = ["solidcraft", "solidcraft-live"];
const GUIDE: &str = include_str!("../../../docs/AI.md");
const GUIDE_START: &str = "### Правила";
const PLACEHOLDER: &str = r"<LOCALAPPDATA>\\GostKit\\templates";

/// Папки пользователя, в которых ИИ-программы держат настройки.
pub struct Homes<'a> {
    pub profile: &'a Path,
    pub roaming: &'a Path,
    pub local: &'a Path,
}

/// Файлы настроек MCP тех программ, которые знает `solidcraft-cli mcp setup`. Только имеющиеся.
pub fn configs(homes: &Homes) -> Vec<PathBuf> {
    let mut files = vec![
        homes.profile.join(".claude.json"),
        homes.profile.join(".cursor/mcp.json"),
        homes.profile.join(".codex/config.toml"),
        homes.profile.join(".copilot/mcp-config.json"),
        homes.profile.join(".config/opencode/opencode.json"),
        homes.roaming.join("Code/User/mcp.json"),
        homes.roaming.join("Claude/claude_desktop_config.json"),
    ];
    // Claude Desktop из магазина и с переносом данных хранит настройки в своих папках.
    for (parent, prefix, rest) in [
        ("Claude-Data", "", ""),
        ("Packages", "Claude_", "LocalCache/Roaming/Claude"),
    ] {
        let Ok(entries) = fs::read_dir(homes.local.join(parent)) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(prefix) {
                files.push(entry.path().join(rest).join("claude_desktop_config.json"));
            }
        }
    }
    files.retain(|file| file.is_file());
    files
}

/// Новый текст настроек с доступом к `folder` (`add`) или без него. `None`: менять нечего.
/// Ошибка: файл не читается как настройки, его не трогаем.
pub fn edit(file: &Path, text: &str, folder: &str, add: bool) -> Result<Option<String>, String> {
    if file.extension().is_some_and(|e| e == "toml") {
        return Ok(edit_toml(text, folder, add));
    }
    let mut config: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|error| error.to_string())?;
    let mut changed = false;
    for section in ["mcpServers", "servers", "mcp"] {
        for name in SERVERS {
            let Some(server) = config.get_mut(section).and_then(|s| s.get_mut(name)) else {
                continue;
            };
            // У opencode программа и аргументы лежат одним списком в `command`.
            let key = if server["command"].is_array() {
                "command"
            } else {
                "args"
            };
            if let Some(args) = server.get_mut(key).and_then(Value::as_array_mut) {
                changed |= edit_args(args, folder, add);
            }
        }
    }
    if !changed {
        return Ok(None);
    }
    let mut new = serde_json::to_string_pretty(&config).map_err(|error| error.to_string())?;
    new.push('\n');
    Ok(Some(new))
}

fn edit_args(args: &mut Vec<Value>, folder: &str, add: bool) -> bool {
    let at = args
        .windows(2)
        .position(|pair| pair[0] == FLAG && pair[1] == folder);
    match (at, add) {
        (None, true) => {
            args.push(FLAG.into());
            args.push(folder.into());
            true
        }
        (Some(at), false) => {
            args.drain(at..at + 2);
            true
        }
        _ => false,
    }
}

/// В TOML правится только строка `args = [...]` наших разделов, остальной файл остаётся как был.
fn edit_toml(text: &str, folder: &str, add: bool) -> Option<String> {
    // Строка JSON годится и как строка TOML.
    let pair = format!(r#", "{FLAG}", {}"#, Value::from(folder));
    let mut ours = false;
    let mut changed = false;
    let lines: Vec<String> = text
        .split_inclusive('\n')
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                ours = SERVERS
                    .iter()
                    .any(|name| trimmed == format!("[mcp_servers.{name}]"));
            } else if ours && trimmed.starts_with("args") && trimmed.ends_with(']') {
                if add && !line.contains(&pair) {
                    if let Some(end) = line.rfind(']') {
                        changed = true;
                        return format!("{}{pair}{}", &line[..end], &line[end..]);
                    }
                } else if !add && line.contains(&pair) {
                    changed = true;
                    return line.replace(&pair, "");
                }
            }
            line.to_string()
        })
        .collect();
    changed.then(|| lines.concat())
}

/// Инструкция для ИИ в виде навыка Claude, с настоящим путём к шаблонам.
pub fn skill(templates: &str) -> String {
    let body = GUIDE.find(GUIDE_START).map_or(GUIDE, |at| &GUIDE[at..]);
    let folder = templates.replace('\\', "/");
    let folder = folder.trim_end_matches('/');
    // Имя файла после папки дописывается той же чертой, что и весь путь.
    let body = body
        .replace(&format!(r"{PLACEHOLDER}\\"), &format!("{folder}/"))
        .replace(PLACEHOLDER, folder);
    format!(
        "---\nname: gostkit\ndescription: Построение и оформление по ГОСТ (ЕСКД) в SolidCraft с \
         плагином GostKit. Читать перед тем, как делать чертёж, спецификацию, основную надпись, \
         позиции или шероховатость в SolidCraft.\n---\n\n# GostKit\n\n{body}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = "C:/Users/test/AppData/Local/GostKit/templates";

    fn round(file: &str, text: &str) -> String {
        let file = Path::new(file);
        let added = edit(file, text, FOLDER, true).unwrap().unwrap();
        assert!(added.contains(FOLDER), "{added}");
        assert_eq!(edit(file, &added, FOLDER, true).unwrap(), None);
        edit(file, &added, FOLDER, false).unwrap().unwrap()
    }

    #[test]
    fn json_formats_get_and_lose_the_folder() {
        for text in [
            r#"{"z":1,"mcpServers":{"solidcraft":{"command":"c","args":["mcp"]},"other":{"args":[]}}}"#,
            r#"{"servers":{"solidcraft":{"command":"c","args":["mcp"]}}}"#,
            r#"{"mcp":{"solidcraft":{"command":["c","mcp"],"enabled":true}}}"#,
        ] {
            let back = round("a.json", text);
            let value: Value = serde_json::from_str(&back).unwrap();
            assert_eq!(value, serde_json::from_str::<Value>(text).unwrap());
        }
    }

    #[test]
    fn toml_touches_only_our_section() {
        let text = "[mcp_servers.other]\nargs = [\"x\"]\n\n[mcp_servers.solidcraft]\n\
                    command = 'c'\nargs = [\"mcp\"]\n";
        assert_eq!(round("config.toml", text), text);
    }

    #[test]
    fn foreign_or_broken_settings_stay() {
        let file = Path::new("a.json");
        assert_eq!(edit(file, r#"{"mcpServers":{}}"#, FOLDER, true), Ok(None));
        assert!(edit(file, "{ // comment\n}", FOLDER, true).is_err());
    }

    #[test]
    fn skill_has_the_real_path() {
        let text = skill(r"C:\Users\test\GostKit\templates");
        assert!(text.starts_with("---\nname: gostkit\n"));
        assert!(text.contains("C:/Users/test/GostKit/templates"));
        assert!(!text.contains("<LOCALAPPDATA>"));
        assert!(text.contains("templates/gost-a4.json"));
    }
}
