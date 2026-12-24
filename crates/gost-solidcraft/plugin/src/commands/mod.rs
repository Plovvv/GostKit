//! Команды плагина, по модулю на команду.

mod about;
mod holes;
mod mass;
mod title;

use crate::craft::plugin::types::PluginError;
use serde_json::Value;

pub use title::fields;

pub fn run(entry: &str, params: &Value) -> Result<Value, PluginError> {
    match entry {
        "about" => Ok(about::run()),
        "title-block" => title::run(params),
        "mass" => mass::run(true),
        "mass-check" => mass::run(false),
        "hole-label" => holes::add(),
        "hole-label-update" => holes::update(),
        _ => Err(crate::host::invalid(
            "entry",
            format!("нет команды `{entry}`"),
        )),
    }
}
