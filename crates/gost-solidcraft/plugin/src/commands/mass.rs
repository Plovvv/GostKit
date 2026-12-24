//! «Обновить массу» и «Проверить массу»: графа «Масса» с запятой и без «kg».
//!
//! SolidCraft такой вид дать не может, поэтому число записывается в графу как текст и само
//! за моделью не следит. Проверка сравнивает его с тем, что SolidCraft считает сейчас.

use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::mass;
use serde_json::{Value, json};

/// Точная масса детали листа в граммах. Для листа по чужому файлу её не узнать.
fn grams(drawing: &Value, sheet: &Value) -> Result<Option<f64>, PluginError> {
    let documents = &sheet["documents"];
    let external = drawing["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|source| source["id"] == documents["source"] && source["path"].is_string());
    if external || documents.is_null() {
        return Ok(None);
    }
    let properties = host::run(
        "component.properties",
        json!({ "component": documents["component"] }),
    )?;
    Ok(properties["total"]["mass_g"].as_f64())
}

#[derive(Default)]
struct Totals {
    sheets: Vec<Value>,
    updated: u32,
    stale: u32,
    left: u32,
}

/// Листы открытого чертежа.
fn drawing_sheets(name: &Value, write: bool, totals: &mut Totals) -> Result<(), PluginError> {
    let drawing = host::run("drawing.inspect", json!({}))?;
    let sheets = drawing["sheets"].as_array().into_iter().flatten();
    for (at, sheet) in sheets.enumerate() {
        let cells = sheet["title_block_cells"].as_array();
        let Some(cell) = cells.into_iter().flatten().find(|c| c["name"] == "mass") else {
            continue;
        };
        let text = cell["text"].as_str().unwrap_or("");
        // `value` есть, только когда в графу вписан свой текст поверх значения.
        let typed = cell["value"].as_str();
        let shown = typed.unwrap_or(text);
        let exact = if mass::needs_grams(shown) {
            grams(&drawing, sheet)?
        } else {
            None
        };
        let wanted = mass::for_title_block(shown, exact);
        let own_text = typed.is_some() && !mass::is_number(text);
        let state = match &wanted {
            Some(wanted) if !own_text && wanted == text => "fresh",
            Some(wanted) if !own_text => {
                if write {
                    host::run(
                        "drawing.sheet.set",
                        json!({ "sheet": sheet["id"], "title_block_overrides": { "mass": wanted } }),
                    )?;
                    totals.updated += 1;
                    "updated"
                } else {
                    totals.stale += 1;
                    "stale"
                }
            }
            _ => {
                totals.left += 1;
                "left"
            }
        };
        totals.sheets.push(json!({
            "drawing": name, "sheet": at + 1, "state": state, "was": text, "mass": wanted
        }));
    }
    Ok(())
}

pub(super) fn open(drawing: &Value) -> Result<(), PluginError> {
    host::run(
        "drawing.open",
        json!({ "drawing": drawing, "reply": "short" }),
    )?;
    Ok(())
}

/// Обходит все чертежи документа и возвращает открытым тот, что был открыт.
pub fn run(write: bool) -> Result<Value, PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| &d["id"]);
    let mut current = before;
    let mut totals = Totals::default();
    for drawing in &drawings {
        if current != Some(&drawing["id"]) {
            open(&drawing["id"])?;
            current = Some(&drawing["id"]);
        }
        drawing_sheets(&drawing["name"], write, &mut totals)?;
    }
    match before {
        Some(id) if current != before => open(id)?,
        None if current.is_some() => {
            host::run("drawing.close", json!({}))?;
        }
        _ => {}
    }
    let Totals {
        sheets,
        updated,
        stale,
        left,
    } = totals;
    let numbers = |state: &str| {
        let list: Vec<String> = sheets
            .iter()
            .filter(|s| s["state"] == state)
            .map(|s| match s["drawing"].as_str() {
                Some(name) if drawings.len() > 1 => format!("{} («{name}»)", s["sheet"]),
                _ => s["sheet"].to_string(),
            })
            .collect();
        list.join(", ")
    };
    let mut message = if sheets.is_empty() {
        "На листах нет графы «Масса» из шаблона ГОСТ.".to_string()
    } else if write {
        format!(
            "Масса записана на листах: {updated}. После изменения модели нажмите «Обновить массу» снова."
        )
    } else if stale > 0 {
        format!(
            "Масса устарела или не оформлена на листах {}. Нажмите «Обновить массу».",
            numbers("stale")
        )
    } else {
        "Масса на листах совпадает с моделью.".to_string()
    };
    if left > 0 {
        message.push_str(&format!(
            " Не тронуты листы {}: там свой текст или масса неизвестна.",
            numbers("left")
        ));
    }
    host::say(&message);
    Ok(json!({ "sheets": sheets, "message": message }))
}
