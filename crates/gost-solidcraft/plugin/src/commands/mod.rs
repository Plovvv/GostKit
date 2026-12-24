//! Команды плагина, по модулю на команду.

mod about;

use crate::craft::plugin::types::PluginError;
use serde_json::Value;

pub fn run(entry: &str, _params: &Value) -> Result<Value, PluginError> {
    match entry {
        "about" => Ok(about::run()),
        _ => Err(crate::host::invalid(
            "entry",
            format!("нет команды `{entry}`"),
        )),
    }
}
