//! «Формат листа»: рамка и основная надпись под другой формат.
//!
//! Графы SolidCraft держит у правого нижнего угла листа, а линии и подписи рамки это значки
//! на своих местах. Поэтому после смены формата в настройках листа они остаются от прежнего.
//! Команда заново берёт из шаблона основную надпись и значки для нужного формата. Сама она
//! при смене формата запуститься не может: SolidCraft такого плагинам не даёт.

use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::title_block::{self as tb, Form};
use gost_solidcraft::template::{self, PAPERS, Paper};
use serde_json::{Value, json};

/// Значение поля «Формат», при котором берётся формат, уже выбранный у листа.
const KEEP: &str = "keep";
/// Поле листа справа и снизу от основной надписи и слева для подшивки, как в шаблонах, мм.
const FRAME: f64 = 5.0;
const BINDING: f64 = 20.0;
/// Начало имён значков рамки.
const OURS: &str = "gost_";
const BLOCK_SYMBOL: &str = "gost_title_block";

/// Формат по коду (`a3`) или по размерам листа и его положение. A4 всегда книжный. Если
/// положение не выбрано, остаётся то, что у листа; с листа A4 на больший формат из окна команды
/// переходим в альбомное.
fn paper(code: &str, orientation: &str, size: [f64; 2]) -> Option<Paper> {
    let long = size[0].max(size[1]);
    let found = PAPERS.into_iter().find(|p| {
        if code == KEEP {
            (p.width.max(p.height) - long).abs() < 0.5
        } else {
            p.code == code
        }
    })?;
    if found.code == "a4" {
        return Some(found);
    }
    let from_a4 = (long - 297.0).abs() < 0.5 && (size[0].min(size[1]) - 210.0).abs() < 0.5;
    let portrait = match orientation {
        "portrait" => true,
        "landscape" => false,
        _ => size[1] > size[0] && !from_a4,
    };
    Some(if portrait { found.turned() } else { found })
}

/// Форма основной надписи по графам листа. Второй и следующие листы без рамки (только что
/// добавленные) получают форму 2а: SolidCraft копирует на них графы первого листа без значков.
fn form(sheet: &Value, at: usize, framed: bool) -> Form {
    if at > 0 && !framed {
        return Form::Next;
    }
    match super::title::form_of(sheet) {
        Some(form @ (Form::First | Form::Text)) => form,
        _ if at == 0 => Form::First,
        _ => Form::Next,
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// Значки рамки на листе и ширина, под которую они стоят.
fn placed<'a>(drawing: &'a Value, sheet: &Value) -> (Vec<&'a Value>, Option<f64>) {
    let name = |placement: &Value| {
        list(&drawing["symbols"])
            .find(|s| s["id"] == placement["symbol"])
            .and_then(|s| s["name"].as_str())
    };
    let ours: Vec<&Value> = list(&drawing["placed_symbols"])
        .filter(|p| p["anchor"]["sheet"] == sheet["id"])
        .filter(|p| name(p).is_some_and(|n| n.starts_with(OURS)))
        .collect();
    let width = ours
        .iter()
        .find(|p| name(p).is_some_and(|n| n.starts_with(BLOCK_SYMBOL)))
        .and_then(|p| p["at"][0].as_f64())
        .map(|x| x + tb::WIDTH + FRAME);
    (ours, width)
}

/// Заметки над основной надписью и в ней (фамилии, технические требования) переезжают
/// вместе с правым краем листа.
fn move_notes(sheet: &Value, from: f64, to: f64) -> Result<(), PluginError> {
    if (from - to).abs() < 0.01 {
        return Ok(());
    }
    let column = from - FRAME - tb::WIDTH..from - FRAME;
    for id in list(&sheet["notes"]) {
        let note = host::run("drawing.note.inspect", json!({ "note": id }))?;
        let record = &note["record"];
        let (Some(x), Some(y)) = (record["at"][0].as_f64(), record["at"][1].as_f64()) else {
            continue;
        };
        if record["anchor"]["sheet"] == sheet["id"] && column.contains(&x) {
            host::run(
                "drawing.note.edit",
                json!({ "note": id, "set": { "at": [x + to - from, y] } }),
            )?;
        }
    }
    Ok(())
}

/// Толстую рамку листов с большой стороной от 841 мм SolidCraft сменить не даёт: она идёт
/// линиями значка поверх рамки чертежа.
fn frame(paper: Paper) -> Vec<Value> {
    let left = BINDING - (paper.width - FRAME - tb::WIDTH);
    let (right, top) = (tb::WIDTH, paper.height - 2.0 * FRAME);
    let corners = [[left, 0.0], [right, 0.0], [right, top], [left, top]];
    let path: Vec<Value> = (0..4)
        .map(|i| json!({ "type": "line", "a": corners[i], "b": corners[(i + 1) % 4] }))
        .collect();
    vec![json!({ "stroke": { "line": "visible", "closed": true, "path": path } })]
}

/// Значок с таким именем: прежний, если он уже есть, иначе новый.
fn symbol(drawing: &Value, name: &str, pieces: &[Value]) -> Result<Value, PluginError> {
    if let Some(found) = list(&drawing["symbols"]).find(|s| s["name"] == name) {
        return Ok(found["id"].clone());
    }
    let made = host::run(
        "drawing.symbol.define",
        json!({ "name": name, "pieces": pieces }),
    )?;
    Ok(made["symbol"].clone())
}

/// Переоформляет один лист и отвечает, сколько видов не поместилось. `None`, если размер листа
/// не из ГОСТ 2.301.
fn sheet(
    sheet: &Value,
    at: usize,
    code: &str,
    orientation: &str,
) -> Result<Option<usize>, PluginError> {
    // Заново: прошлый лист мог добавить значки.
    let drawing = host::run("drawing.inspect", json!({}))?;
    let (old, width) = placed(&drawing, sheet);
    let form = form(sheet, at, !old.is_empty());
    let size = [0, 1].map(|i| sheet["size_mm"][i].as_f64().unwrap_or(0.0));
    let Some(paper) = paper(code, orientation, size) else {
        return Ok(None);
    };
    let new = template::template(paper, form);
    let blank = &new["sheets"][0];
    let reply = host::run(
        "drawing.sheet.set",
        json!({
            "sheet": sheet["id"],
            "size": blank["sheet"]["size"],
            "orientation": blank["sheet"]["orientation"],
            "title_block": blank["title_block"],
            "line_group": paper.line().1,
        }),
    )?;
    for placement in old {
        host::run(
            "drawing.symbol.placed.delete",
            json!({ "placement": placement["id"] }),
        )?;
    }
    for place in list(&new["placed_symbols"]) {
        let Some(definition) = list(&new["symbols"]).find(|s| s["id"] == place["symbol"]) else {
            continue;
        };
        let name = definition["name"].as_str().unwrap_or_default();
        let mut pieces: Vec<Value> = list(&definition["pieces"]).cloned().collect();
        let block = name == BLOCK_SYMBOL;
        if block && paper.line().0 > 0.5 {
            pieces.extend(frame(paper));
        }
        // Основная надпись у каждого формата своя («Формат А3»), остальные значки общие.
        let name = match form {
            _ if !block => name.to_string(),
            Form::First => format!("{name}_{}_{}", paper.code, paper.width),
            Form::Text => format!("{name}_text_{}_{}", paper.code, paper.width),
            Form::Next => format!("{name}_next_{}_{}", paper.code, paper.width),
        };
        let id = symbol(&drawing, &name, &pieces)?;
        let degrees = place["angle"].as_f64().unwrap_or(0.0).to_degrees();
        host::run(
            "drawing.symbol.place",
            json!({
                "symbol": id,
                "anchor": { "sheet": sheet["id"] },
                "at": place["at"],
                "angle": degrees,
            }),
        )?;
    }
    if let Some(width) = width {
        move_notes(sheet, width, paper.width)?;
    }
    // Общий знак шероховатости стоит в правом верхнем углу нового листа.
    super::roughness::refit_common(&drawing, &sheet["id"], [paper.width, paper.height])?;
    Ok(Some(list(&reply["outside"]).count()))
}

/// Значки прежнего формата, которых больше нет ни на одном листе.
fn forget_unused() -> Result<(), PluginError> {
    let drawing = host::run("drawing.inspect", json!({}))?;
    for symbol in list(&drawing["symbols"]) {
        let used = list(&drawing["placed_symbols"]).any(|p| p["symbol"] == symbol["id"]);
        if !used && symbol["name"].as_str().is_some_and(|n| n.starts_with(OURS)) {
            host::run("drawing.symbol.delete", json!({ "symbol": symbol["id"] }))?;
        }
    }
    Ok(())
}

pub fn run(params: &Value) -> Result<Value, PluginError> {
    let code = params["format"].as_str().unwrap_or(KEEP);
    let orientation = params["orientation"].as_str().unwrap_or(KEEP);
    // 0: все листы.
    let only = params["sheet"].as_u64().unwrap_or(0);
    let list_reply = host::run("drawing.list", json!({}))?;
    let drawings: Vec<Value> = list(&list_reply["drawings"]).cloned().collect();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| &d["id"]);
    let mut current = before;
    let (mut done, mut skipped, mut outside) = (0, 0, 0);
    for drawing in &drawings {
        // У титульного листа нет основной надписи, переоформлять нечего.
        if [super::documents::TITLE, super::documents::APPROVAL]
            .iter()
            .any(|name| drawing["name"] == *name)
        {
            continue;
        }
        if current != Some(&drawing["id"]) {
            super::mass::open(&drawing["id"])?;
            current = Some(&drawing["id"]);
        }
        let inspected = host::run("drawing.inspect", json!({}))?;
        // Чертежи без рамки GostKit не трогаем.
        if !list(&inspected["symbols"])
            .any(|s| s["name"].as_str().is_some_and(|n| n.starts_with(OURS)))
        {
            continue;
        }
        let first = &inspected["sheets"][0]["documents"];
        for (at, one) in list(&inspected["sheets"]).enumerate() {
            if only != 0 && only != at as u64 + 1 {
                continue;
            }
            match sheet(one, at, code, orientation)? {
                Some(views) => {
                    done += 1;
                    outside += views;
                    // У добавленного листа без видов графа обозначения пустая: он о той же
                    // детали, что и первый.
                    if at > 0 && one["documents"].is_null() && !first.is_null() {
                        host::run(
                            "drawing.sheet.set",
                            json!({ "sheet": one["id"], "documents": first }),
                        )?;
                    }
                }
                None => skipped += 1,
            }
        }
        forget_unused()?;
    }
    match before {
        Some(id) if current != before => super::mass::open(id)?,
        None if current.is_some() => {
            host::run("drawing.close", json!({}))?;
        }
        _ => {}
    }
    let mut message = if done == 0 {
        "Листов с рамкой GostKit не нашлось.".to_string()
    } else {
        format!("Рамка переоформлена на листах: {done}.")
    };
    if skipped > 0 {
        message.push_str(&format!(
            " Нестандартный размер, не тронуто листов: {skipped}."
        ));
    }
    if outside > 0 {
        message.push_str(" Часть видов не помещается на листе: передвиньте их.");
    }
    host::say(&message);
    Ok(json!({ "sheets": done, "message": message }))
}
