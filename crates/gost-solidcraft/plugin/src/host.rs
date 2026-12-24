//! Общее для всех команд: сообщения пользователю и ошибки. И вызовы команд SolidCraft.

use crate::craft::plugin::commands;
use crate::craft::plugin::log::{self, Level};
use crate::craft::plugin::types::{FieldFailure, PluginError};
use serde_json::Value;

/// Текст в строке состояния и в списке сообщений. Уровень `warn` выбран намеренно: сообщения
/// уровня `info` SolidCraft в строке состояния не показывает.
pub fn say(text: &str) {
    log::log(Level::Warn, text);
}

/// Выполняет команду SolidCraft. Команда должна быть названа в `package/plugin.json`.
pub fn run(command: &str, args: Value) -> Result<Value, PluginError> {
    let reply = commands::run(command, &args.to_string())?;
    serde_json::from_str(&reply).map_err(|e| invalid(command, e))
}

pub fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.into(),
        reason: reason.to_string(),
    })
}
