//! Команды плагина, по модулю на команду.

mod busy;
mod circles;
mod diameter;
mod documents;
mod format;
mod holes;
mod local_section;
mod mass;
mod panel;
mod phrases;
mod position;
mod reference;
mod requirements;
mod roughness;
mod spec;
mod title;
mod uncut;

use crate::craft::plugin::types::PluginError;
use serde_json::Value;

/// Чертёжный шрифт GostKit: шаблоны называют его, но `drawing.template.apply` его не переносит.
const FONT: &str = "GostKit Type A 75";

/// Поставлена ли галочка «Не рассекать»; если настройки не читаются, считаем, что нет.
pub fn uncut_enabled() -> bool {
    uncut::enabled().unwrap_or(false)
}

/// Заполняет окно команды тем, что уже есть в модели.
pub fn fields(entry: &str, values: &Value) -> Result<Value, PluginError> {
    match entry {
        "requirements" => requirements::fields(values),
        "phrases" => phrases::fields(values),
        "spec-section" => spec::fields(values),
        "title-page" => documents::fields(values),
        _ => title::fields(values),
    }
}

pub fn run(entry: &str, params: &Value) -> Result<Value, PluginError> {
    match entry {
        "show-panel" => panel::show(),
        "pick" => panel::pick(params),
        "panel-refresh" => panel::refresh(),
        "apply" => panel::apply(),
        "sheet-format" => format::run(params),
        "title-block" => title::run(params),
        "title-accept" => title::accept(),
        "requirements" => requirements::run(params),
        "reference-size" => reference::run(),
        "diameter" => diameter::run(),
        "phrases" => phrases::run(params),
        "spec" => spec::run(params),
        "spec-section" => spec::set(params),
        "purchased-list" => documents::lists(params),
        "change-log" => documents::change_log(),
        "title-page" => documents::title(params),
        "help" => Ok(serde_json::json!({})),
        "mass-check" => mass::run(false),
        "hole-label" => holes::add(),
        "local-section" => local_section::add(),
        "hole-label-update" => holes::update(),
        "roughness" => roughness::run(params),
        "position" => position::add(),
        "position-update" => position::update(),
        "uncut-toggle" => uncut::toggle(params),
        "roughness-common" => {
            let mut params = params.clone();
            params["place"] = "common".into();
            roughness::run(&params)
        }
        _ if entry.starts_with("open-") => panel::open(&entry["open-".len()..]),
        _ => Err(crate::host::invalid(
            "entry",
            format!("нет команды `{entry}`"),
        )),
    }
}
