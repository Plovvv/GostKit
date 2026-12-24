//! Общее для всех команд: сообщения пользователю и ошибки. Сюда же добавятся вызовы команд SolidCraft.

use crate::craft::plugin::log::{self, Level};
use crate::craft::plugin::types::{FieldFailure, PluginError};

/// Текст в строке состояния и в списке сообщений. Уровень `warn` выбран намеренно: сообщения
/// уровня `info` SolidCraft в строке состояния не показывает.
pub fn say(text: &str) {
    log::log(Level::Warn, text);
}

pub fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.into(),
        reason: reason.to_string(),
    })
}
