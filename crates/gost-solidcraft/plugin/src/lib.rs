//! Плагин GostKit для SolidCraft: тонкая оболочка, вся логика ГОСТ живёт в крейтах ядра.
//!
//! Новая команда: модуль в `commands/`, строка в `commands::run` и запись в `package/plugin.json`.

wit_bindgen::generate!({ path: "wit", world: "panel-dialog-plugin" });

mod commands;
mod host;
mod ui;

use craft::plugin::types::PluginError;
use exports::craft::plugin::dialog_provider::Guest as Dialog;
use exports::craft::plugin::entry::Guest;

struct Plugin;

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let params = serde_json::from_str(&params).map_err(|e| host::invalid("params", e))?;
        commands::run(&entry, &params).map(|reply| reply.to_string())
    }
}

impl Dialog for Plugin {
    fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
        let values = serde_json::from_str(&values).map_err(|e| host::invalid("values", e))?;
        commands::fields(&entry, &values).map(|reply| reply.to_string())
    }
}

export!(Plugin);
