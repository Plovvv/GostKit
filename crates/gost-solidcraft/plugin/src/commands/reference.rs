//! «Звёздочка у размера»: отмечает выделенные на чертеже размеры как справочные и сразу
//! дописывает или убирает пункт о них в технических требованиях (ГОСТ 2.307-2011, п. 4.3).

use super::{requirements, title};
use crate::craft::plugin::types::PluginError;
use crate::host;
use serde_json::{Value, json};

const PICK: &str = "Щёлкните по размеру и нажмите ещё раз.";

/// Размеры видов листа.
fn dimensions(sheet: &Value) -> impl Iterator<Item = &str> {
    let views = sheet["views"].as_array().into_iter().flatten();
    views
        .flat_map(|view| view["dimensions"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
}

fn inspect(id: &str) -> Result<Value, PluginError> {
    host::run("drawing.dimension.inspect", json!({ "dimension": id }))
}

fn marked(dimension: &Value) -> bool {
    dimension["text"].as_str().is_some_and(|t| t.contains('*'))
}

/// Сколько размеров детали на открытом чертеже отмечены звёздочкой.
pub(super) fn count(drawing: &Value, part: u64) -> Result<usize, PluginError> {
    let mut count = 0;
    for sheet in drawing["sheets"].as_array().into_iter().flatten() {
        if !title::documents(drawing, sheet, part) {
            continue;
        }
        for id in dimensions(sheet) {
            count += usize::from(marked(&inspect(id)?));
        }
    }
    Ok(count)
}

/// Новый свой текст размера: `None` — менять нечего, `Some(Null)` — снова писать число.
fn retext(dimension: &Value, mark: bool) -> Option<Value> {
    if marked(dimension) == mark {
        return None;
    }
    let own = dimension["record"]["override_text"].as_str();
    if mark {
        // Сразу за числом: у диаметра на полке после него идут пустые строки.
        let own = own.unwrap_or("{value}");
        let marked = if own.contains("{value}") {
            own.replacen("{value}", "{value}*", 1)
        } else {
            format!("{own}*")
        };
        return Some(marked.into());
    }
    let plain = own?.replace('*', "");
    Some(match plain.as_str() {
        "{value}" | "" => Value::Null,
        _ => plain.into(),
    })
}

/// Ставит звёздочку выделенным размерам, а если она уже есть у всех, снимает.
pub fn run() -> Result<Value, PluginError> {
    let refuse = |message: &str| {
        host::say(message);
        Ok(json!({ "dimensions": 0, "message": message }))
    };
    let selection = host::run("selection.get", json!({ "detail": false }))?;
    let picked: Vec<&str> = selection["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"] == "drawing")
        .filter_map(|item| item["object"].as_str())
        .collect();
    if picked.is_empty() {
        return refuse(PICK);
    }
    let drawing = host::run("drawing.inspect", json!({}))?;
    let mut sheets = drawing["sheets"].as_array().into_iter().flatten();
    let Some(sheet) = sheets.find(|sheet| dimensions(sheet).any(|id| picked.contains(&id))) else {
        return refuse(PICK);
    };
    let mut found = Vec::new();
    for id in dimensions(sheet).filter(|id| picked.contains(id)) {
        let info = inspect(id)?;
        // У цепочек и наборов своего текста нет.
        if info["text"].is_string() {
            found.push((id, info));
        }
    }
    if found.is_empty() {
        return refuse("Этому виду размера звёздочку можно поставить только вручную.");
    }
    let mark = found.iter().any(|(_, info)| !marked(info));
    let mut changed = 0;
    for (id, info) in &found {
        if let Some(text) = retext(info, mark) {
            host::run(
                "drawing.dimension.edit",
                json!({ "dimension": id, "set": { "override_text": text } }),
            )?;
            changed += 1;
        }
    }
    let component = sheet["documents"]["component"].as_u64().unwrap_or(0);
    let total = count(&host::run("drawing.inspect", json!({}))?, component)?;
    host::quiet(|| requirements::mark(component, total))?;
    // Коротко: в панели видно две строки.
    let message = match (mark, total) {
        (true, 1) => "Готово: «Размер для справок».",
        (true, _) => "Готово: «Размеры для справок».",
        (false, _) => "Звёздочка убрана.",
    };
    host::say(message);
    Ok(json!({ "dimensions": changed, "message": message }))
}
