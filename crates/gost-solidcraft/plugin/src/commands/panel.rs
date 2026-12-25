//! Кнопки панели «ГОСТ»: «Оформить по ГОСТ» и открытие окон.

use super::{diameter, format, holes, mass, position, roughness, spec, title};
use crate::craft::plugin::forms;
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::ui;
use crate::host;
use serde_json::{Value, json};

/// Нажатие в панели не открывает окно команды: его открывает эта кнопка.
pub fn open(entry: &str) -> Result<Value, PluginError> {
    // Если окну нечего делать, говорим это сразу, не открывая его.
    let refusal = match entry {
        "spec" if !spec::is_assembly()? => Some(spec::NOT_ASSEMBLY),
        "roughness" if !roughness::has_face()? => Some(roughness::NO_FACE),
        _ => None,
    };
    if let Some(message) = refusal {
        host::say(message);
        return Ok(json!({ "message": message }));
    }
    forms::open(entry, "{}")?;
    Ok(json!({}))
}

/// Всё, что раньше делали четыре кнопки: забрать набранное с листа, переделать рамку под формат,
/// обновить массу, фамилии и подписи отверстий.
pub fn apply() -> Result<Value, PluginError> {
    // Сначала набранное: новая основная надпись его уже не покажет.
    let taken = host::quiet(accept_all)?;
    let framed = host::quiet(|| format::run(&json!({})))?;
    if framed["sheets"] == 0 {
        let message =
            "Нет чертежа в рамке ГОСТ. Создайте чертёж (Файл, «Новый чертёж») и нажмите ещё раз.";
        host::say(message);
        return Ok(json!({ "sheets": 0, "message": message }));
    }
    // Ещё раз: на новой рамке обновить массу и фамилии.
    host::quiet(accept_all)?;
    let holes = host::quiet(holes::update)?;
    host::quiet(position::update)?;
    let diameters = diameters()?;
    let mut message = format!("Оформлено по ГОСТ, листов: {}.", framed["sheets"]);
    if !taken.is_empty() {
        message += &format!(" Перенесено с листа в модель: {}.", taken.join(", "));
    }
    if diameters > 0 {
        message += &format!(" Диаметры переделаны по ГОСТ: {diameters}.");
    }
    // Из сообщений шагов остаётся только то, что человеку надо поправить самому.
    for (step, signs) in [
        (&framed, ["Нестандартный размер", "не помещается"]),
        (&holes, ["Не найдено отверстие", "шрифт"]),
    ] {
        if let Some(text) = step["message"].as_str()
            && signs.iter().any(|sign| text.contains(sign))
        {
            message = format!("{message} {text}");
        }
    }
    host::say(&message);
    Ok(json!({ "sheets": framed["sheets"], "message": message }))
}

/// Размеры диаметров на всех чертежах модели, с возвратом к открытому.
fn diameters() -> Result<usize, PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings.iter().find(|d| d["open"] == true);
    let mut done = 0;
    for drawing in &drawings {
        mass::open(&drawing["id"])?;
        done += diameter::convert_all(&[])?.0;
    }
    match before {
        Some(drawing) => mass::open(&drawing["id"])?,
        None if !drawings.is_empty() => {
            host::run("drawing.close", json!({}))?;
        }
        None => {}
    }
    Ok(done)
}

/// «Забрать с листа» по всем чертежам модели, с возвратом к открытому. Возвращает названия
/// перенесённых граф.
fn accept_all() -> Result<Vec<String>, PluginError> {
    let mut taken = Vec::new();
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings.iter().find(|d| d["open"] == true);
    for drawing in &drawings {
        mass::open(&drawing["id"])?;
        let reply = title::accept()?;
        for name in reply["taken"].as_array().into_iter().flatten() {
            if let Some(name) = name.as_str().map(str::to_string)
                && !taken.contains(&name)
            {
                taken.push(name);
            }
        }
    }
    match before {
        Some(drawing) => mass::open(&drawing["id"])?,
        None if !drawings.is_empty() => {
            host::run("drawing.close", json!({}))?;
        }
        None => {}
    }
    Ok(taken)
}

/// Возвращает панель «ГОСТ», если её закрыли.
pub fn show() -> Result<Value, PluginError> {
    ui::show_panel("gost", true)?;
    Ok(json!({}))
}
