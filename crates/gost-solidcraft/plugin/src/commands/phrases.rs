//! «Список фраз»: правка списка фраз для технических требований.
//!
//! Список лежит в настройках пользователя SolidCraft (`user-storage`), а не в детали: он общий
//! для всех чертежей и переживает обновление GostKit.

use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::user_storage;
use crate::host;
use gost_core::phrases::Phrases;
use serde_json::{Value, json};

const KEY: &str = "phrases";
/// Столько знаков фразы видно в выпадающем списке.
const SHOWN: usize = 48;

pub fn load() -> Result<Phrases, PluginError> {
    match user_storage::get(KEY)? {
        Some(text) => {
            let mut phrases: Phrases =
                serde_json::from_str(&text).map_err(|e| host::invalid(KEY, e))?;
            phrases.adopt();
            Ok(phrases)
        }
        None => Ok(Phrases::default()),
    }
}

pub fn save(phrases: &Phrases) -> Result<(), PluginError> {
    if *phrases == Phrases::default() {
        user_storage::remove(KEY)?;
        return Ok(());
    }
    let text = serde_json::to_string(phrases).map_err(|e| host::invalid(KEY, e))?;
    user_storage::set(KEY, &text)
}

/// Варианты выпадающего списка: пустой с названием `none` и все фразы.
pub fn choices(phrases: &Phrases, none: &str) -> Vec<Value> {
    let mut choices = vec![json!({ "const": "", "title": none })];
    for phrase in phrases.list() {
        let mut title: String = phrase.chars().take(SHOWN).collect();
        if title.len() < phrase.len() {
            title.push('…');
        }
        choices.push(json!({ "const": phrase, "title": title }));
    }
    choices
}

/// Заполняет окно выбранной фразой.
pub fn fields(values: &Value) -> Result<Value, PluginError> {
    let chosen = values["phrase"].as_str().unwrap_or("");
    Ok(json!({
        "phrase": { "choices": choices(&load()?, "Добавить новую") },
        "text": { "default": chosen },
        "delete": { "visible": !chosen.is_empty() },
    }))
}

pub fn run(params: &Value) -> Result<Value, PluginError> {
    let chosen = params["phrase"].as_str().unwrap_or("");
    let text = params["text"].as_str().unwrap_or("").trim();
    let mut phrases = load()?;
    let message = if params["reset"] == true {
        phrases = Phrases::default();
        "Список фраз снова стандартный."
    } else if params["delete"] == true && !chosen.is_empty() {
        if phrases.set(chosen, None) {
            "Фраза удалена."
        } else {
            "Такой фразы в списке нет."
        }
    } else if text.is_empty() {
        "Впишите текст фразы."
    } else if chosen.is_empty() {
        if phrases.add(text) {
            "Фраза добавлена."
        } else {
            "Такая фраза уже есть."
        }
    } else if text != chosen && phrases.set(chosen, Some(text)) {
        "Фраза изменена."
    } else {
        "Изменений нет."
    };
    save(&phrases)?;
    host::say(message);
    Ok(json!({ "message": message }))
}
