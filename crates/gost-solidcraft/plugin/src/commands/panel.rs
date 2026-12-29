//! Кнопки панели «ГОСТ»: «Оформить по ГОСТ» и открытие окон.

use super::{
    diameter, format, holes, local_section, mass, position, roughness, spec, title, uncut,
};
use crate::craft::plugin::forms;
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::ui;
use crate::host;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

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
    let lost = host::quiet(local_section::update)?;
    // Разрезы не должны ронять всё оформление: о неудаче говорим отдельно.
    let uncut = host::quiet(uncut::apply_if_enabled);
    let (diameters, axes) = diameters()?;
    let mut message = format!("Оформлено по ГОСТ, листов: {}.", framed["sheets"]);
    if !taken.is_empty() {
        message += &format!(" Перенесено с листа в модель: {}.", taken.join(", "));
    }
    if uncut.is_err() {
        message += " Разрезы стандартных изделий не обработаны: снимите галочку и поставьте снова.";
    }
    if lost > 0 {
        message += &format!(" Убрано местных разрезов без отверстия или вида: {lost}.");
    }
    if diameters.shelved > 0 {
        message += &format!(" Диаметры на полке: {}.", diameters.shelved);
    }
    if axes > 0 {
        message += &format!(" Осевые линии включены на видах: {axes}.");
    }
    // Удаление не должно проходить молча.
    if diameters.removed > 0 {
        message += &format!(
            " Убрано повторных размеров отверстий: {}.",
            diameters.removed
        );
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

/// Размеры диаметров и виды на всех чертежах модели, с возвратом к открытому. Второе число:
/// на скольких видах включились осевые линии.
fn diameters() -> Result<(diameter::Done, usize), PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings.iter().find(|d| d["open"] == true);
    let mut done = diameter::Done::default();
    let mut axes = 0;
    for drawing in &drawings {
        mass::open(&drawing["id"])?;
        let one = diameter::convert_all(&[])?;
        done.shelved += one.shelved;
        done.removed += one.removed;
        axes += views()?;
    }
    match before {
        Some(drawing) => mass::open(&drawing["id"])?,
        None if !drawings.is_empty() => {
            host::run("drawing.close", json!({}))?;
        }
        None => {}
    }
    Ok((done, axes))
}

/// Приводит в порядок виды открытого чертежа и возвращает, на скольких включились осевые.
///
/// Осевые и центровые линии SolidCraft ставит сам, но только по просьбе: без них на разрезах и
/// боковых видах нет осей отверстий и тел вращения (ГОСТ 2.303-68, табл. 1, п. 4).
///
/// Из подписей убираются английские слова, которые ставит SolidCraft:
/// «DETAIL B / SCALE 4:1» становится «B / 4:1» (ГОСТ 2.305-2008, п. 8.2). Свои слова человека не
/// трогаются, буквы и масштаб остаются живыми.
fn views() -> Result<usize, PluginError> {
    let mut axes = 0;
    let drawing = host::run("drawing.inspect", json!({}))?;
    let sheets = drawing["sheets"].as_array().into_iter().flatten();
    for view in sheets.flat_map(|sheet| sheet["views"].as_array().into_iter().flatten()) {
        let id = &view["id"];
        // Вид, где осевые невозможны (наглядный, не построился), пропускается.
        let marks = host::run(
            "drawing.auto_center_mark.set",
            json!({ "view": id, "enabled": true }),
        );
        if marks.is_ok_and(|m| m["changed"] == true) {
            axes += 1;
        }
        let info = host::run("drawing.view.inspect", json!({ "view": id }))?;
        let mut set = serde_json::Map::new();
        let label = &info["label"];
        if matches!(label["words"].as_str(), Some("VIEW" | "DETAIL")) {
            set.insert("words".into(), "".into());
        }
        if label["scale_words"] == "SCALE" {
            set.insert("scale_words".into(), "".into());
        }
        if !set.is_empty() {
            host::run(
                "drawing.view.edit",
                json!({ "view": id, "set": { "label": set } }),
            )?;
        }
    }
    Ok(axes)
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
    host::fill("");
    Ok(json!({}))
}

/// Щелчок по строке списка: номер строки кончается именем действия.
pub fn pick(params: &Value) -> Result<Value, PluginError> {
    let row = params["row"].as_str().unwrap_or_default();
    match row.split_once('-') {
        Some((id, entry)) if !entry.starts_with('#') => {
            // Первая цифра номера отличает действия, остальные — их порядок.
            let at = id.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0);
            let entry = if entry.starts_with('!') {
                host::action(at).unwrap_or_default()
            } else {
                entry
            };
            host::CLICKED.store(at, Ordering::Relaxed);
            super::run(entry, &json!({}))
        }
        _ => Ok(json!({})),
    }
}

/// SolidCraft зовёт это при открытии и смене документа: без этого списки панели пустые.
pub fn refresh() -> Result<Value, PluginError> {
    host::fill("");
    Ok(json!({}))
}
