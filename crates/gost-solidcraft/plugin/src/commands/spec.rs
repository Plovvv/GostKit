//! «Спецификация»: лист по ГОСТ Р 2.106-2019 из состава сборки, и «Раздел и формат» детали.
//!
//! Рамку плагин начертить не может (команды для неё нет), поэтому спецификация делается из
//! пустого чертежа в рамке ГОСТ (кнопка создаёт его сама), а потом обновляется на месте.

use gost_core::sheet::{self, Align, Page, Text};
use gost_core::spec::Spec;
use gost_core::title_block::{Form, Line};
use gost_model::Section;
use gost_solidcraft::bom_import::{self, Document, PROPERTY};
use gost_solidcraft::template::{PAPERS, template};
use serde_json::{Map, Value, json};

use crate::craft::plugin::types::PluginError;
use crate::host::{self, invalid, run as host_run};

pub const DRAWING: &str = "Спецификация";
/// Значки спецификации и рамки: всё, что начинается так, при обновлении чертится заново.
const OURS: &str = "gost_";
/// Больше стольких текстов в одном значке SolidCraft не принимает.
const TEXTS: usize = 64;

const SECTIONS: [Section; 9] = [
    Section::Documentation,
    Section::Complexes,
    Section::AssemblyUnits,
    Section::Parts,
    Section::SoftwareAndDatabases,
    Section::StandardProducts,
    Section::OtherProducts,
    Section::Materials,
    Section::Kits,
];

// ───── Чертёж ─────

fn stroke(line: &Line) -> Value {
    let kind = if line.thick { "visible" } else { "thin" };
    json!({"stroke": {"line": kind, "closed": false,
        "path": [{"type": "line", "a": line.from, "b": line.to}]}})
}

fn written(text: &Text, at: [f64; 2]) -> Value {
    let align = match text.align {
        Align::Left => "left",
        Align::Centre => "centre",
    };
    json!({"text": {"at": at, "cap_mm": text.cap, "align": align,
        "content": [{"text": text.text}]}})
}

fn define(name: &str, pieces: Vec<Value>) -> Result<Value, PluginError> {
    let made = host_run(
        "drawing.symbol.define",
        json!({"name": name, "pieces": pieces}),
    )?;
    Ok(made["symbol"].clone())
}

fn place(symbol: &Value, sheet: &Value, at: Value, degrees: f64) -> Result<(), PluginError> {
    host_run(
        "drawing.symbol.place",
        json!({"symbol": symbol, "anchor": {"sheet": sheet}, "at": at, "angle": degrees}),
    )?;
    Ok(())
}

/// Значки рамки из шаблона: определяет их и отдаёт, где какой стоит.
fn frame(made: &Value, suffix: &str) -> Result<Vec<(Value, Value, f64)>, PluginError> {
    let mut placed = Vec::new();
    let symbols = made["symbols"].as_array().cloned().unwrap_or_default();
    for symbol in &symbols {
        let Some(place) = made["placed_symbols"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["symbol"] == symbol["id"])
        else {
            continue;
        };
        let name = format!("{}{suffix}", symbol["name"].as_str().unwrap_or(OURS));
        let pieces = symbol["pieces"].as_array().cloned().unwrap_or_default();
        placed.push((
            define(&name, pieces)?,
            place["at"].clone(),
            place["angle"].as_f64().unwrap_or(0.0).to_degrees(),
        ));
    }
    Ok(placed)
}

/// Линии таблицы и подписи граф для одной формы.
fn table(page: &Page, suffix: &str) -> Result<Vec<(Value, Value, f64)>, PluginError> {
    let mut grid: Vec<Value> = page.grid.iter().map(stroke).collect();
    grid.extend(sheet::headers().iter().map(|t| written(t, t.at)));
    // Повёрнутые подписи: в значке лежат боком, значок повёрнут на 90°.
    let vertical = sheet::vertical_headers()
        .iter()
        .map(|t| written(t, [t.at[1], -t.at[0]]))
        .collect();
    Ok(vec![
        (
            define(&format!("gost_spec_grid{suffix}"), grid)?,
            json!([0.0, 0.0]),
            0.0,
        ),
        (
            define(&format!("gost_spec_headers{suffix}"), vertical)?,
            json!([0.0, 0.0]),
            90.0,
        ),
    ])
}

fn draw_rows(page: &Page, number: usize, sheet: &Value) -> Result<(), PluginError> {
    let chunks: Vec<&[Text]> = page.texts.chunks(TEXTS).collect();
    for (part, texts) in chunks.iter().enumerate() {
        let mut pieces: Vec<Value> = texts.iter().map(|t| written(t, t.at)).collect();
        if part == 0 {
            pieces.extend(page.underlines.iter().map(stroke));
        }
        let symbol = define(&format!("gost_spec_rows_{number}_{part}"), pieces)?;
        place(&symbol, sheet, json!([0.0, 0.0]), 0.0)?;
    }
    Ok(())
}

/// Чертёж другого документа: спецификацию в нём не чертят.
fn other(drawing: &Value) -> bool {
    super::documents::is_other(drawing["name"].as_str().unwrap_or(""))
}

/// Открытый чертёж спецификации или пустой чертёж в рамке ГОСТ, в котором её сделать.
fn open_drawing() -> Result<Value, PluginError> {
    let list = host_run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    // Прежняя спецификация, иначе открытый пустой чертёж, иначе новый.
    let target = drawings
        .iter()
        .find(|d| d["name"] == DRAWING)
        .or_else(|| drawings.iter().find(|d| d["open"] == true && !other(d)))
        .or(match drawings.as_slice() {
            [only] if !other(only) => Some(only),
            _ => None,
        });
    if let Some(drawing) = target {
        if drawing["open"] != true {
            super::mass::open(&drawing["id"])?;
        }
        if let Some(inspected) = blank()? {
            return Ok(inspected);
        }
    }
    // Шаблон из настроек SolidCraft подставляет только своим окнам, поэтому берём свой: папка
    // шаблонов GostKit открыта плагину только на чтение (`permissions` в plugin.json).
    let own = json!({ "template": "grant:templates/gost-a4.json" });
    if host_run("drawing.create", own).is_ok()
        && let Some(drawing) = blank()?
    {
        return Ok(drawing);
    }
    // Шаблона нет на месте: берём заводской лист и ставим ему формат и поля.
    host_run("drawing.create", json!({}))?;
    let created = host_run("drawing.inspect", json!({}))?;
    host_run(
        "drawing.sheet.set",
        json!({"sheet": created["sheets"][0]["id"], "size": {"standard": "a4"},
            "orientation": "portrait", "margins": {"left_mm": 20.0, "right_mm": 5.0,
            "top_mm": 5.0, "bottom_mm": 5.0}}),
    )?;
    blank()?.ok_or_else(|| {
        invalid(
            "drawing",
            "не получилось подготовить лист спецификации. Создайте чертёж вручную \
             («Файл», «Новый чертёж») и нажмите ещё раз",
        )
    })
}

/// Спецификация есть только у сборки. Состав SolidCraft отдаёт и для одной детали (её самой),
/// поэтому смотрим на компоненты.
pub fn is_assembly() -> Result<bool, PluginError> {
    let list = host_run("component.list", json!({}))?;
    Ok(list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| c["id"].as_u64().is_some_and(|id| id != 0)))
}

pub const NOT_ASSEMBLY: &str =
    "Спецификация делается для сборки. Откройте сборку и нажмите ещё раз.";

/// Открытый чертёж, если в нём можно чертить спецификацию: рамка ГОСТ и ни одного вида,
/// или это уже спецификация.
fn blank() -> Result<Option<Value>, PluginError> {
    let inspected = host_run("drawing.inspect", json!({}))?;
    let sheets = inspected["sheets"].as_array().cloned().unwrap_or_default();
    let empty = sheets
        .iter()
        .all(|s| s["views"].as_array().is_none_or(Vec::is_empty));
    let framed = sheets.first().is_some_and(|s| {
        s["margins"]["left_mm"].as_f64() == Some(20.0)
            && s["margins"]["right_mm"].as_f64() == Some(5.0)
    });
    Ok((framed && empty).then_some(inspected))
}

/// Чертит спецификацию. Старые листы и значки убираются, набранное в основной надписи
/// первого листа остаётся.
fn draw(inspected: &Value, pages: &[Page]) -> Result<(), PluginError> {
    let sheets = inspected["sheets"].as_array().cloned().unwrap_or_default();
    let Some((first, rest)) = sheets.split_first() else {
        return Err(invalid("drawing", "в чертеже нет листов"));
    };
    for sheet in rest {
        host_run(
            "drawing.sheet.delete",
            json!({"sheet": sheet["id"], "contents": "delete"}),
        )?;
    }
    for symbol in inspected["symbols"].as_array().into_iter().flatten() {
        if symbol["name"].as_str().is_some_and(|n| n.starts_with(OURS)) {
            host_run(
                "drawing.symbol.delete",
                json!({"symbol": symbol["id"], "placements": "delete"}),
            )?;
        }
    }

    let [a4, ..] = PAPERS;
    let text_sheet = template(a4, Form::Text);
    let next_sheet = template(a4, Form::Next);
    host_run(
        "drawing.set",
        json!({"name": DRAWING, "font": text_sheet["font"], "line_group": text_sheet["line_group"]}),
    )?;
    host_run(
        "drawing.sheet.set",
        json!({"sheet": first["id"], "name": "Лист 1", "size": {"standard": "a4"}, "orientation": "portrait",
            "title_block": text_sheet["sheets"][0]["title_block"]}),
    )?;

    let mut first_symbols = frame(&text_sheet, "")?;
    let mut next_symbols = Vec::new();
    for (number, page) in pages.iter().enumerate() {
        let sheet = if number == 0 {
            first_symbols.extend(table(page, "")?);
            first["id"].clone()
        } else {
            if number == 1 {
                next_symbols = frame(&next_sheet, "_next")?;
                next_symbols.extend(table(page, "_next")?);
            }
            let mut params = json!({"name": format!("Лист {}", number + 1), "size": {"standard": "a4"}, "orientation": "portrait",
                "title_block": next_sheet["sheets"][0]["title_block"]});
            if first["documents"].is_object() {
                params["documents"] = first["documents"].clone();
            }
            host_run("drawing.sheet.add", params)?["sheet"].clone()
        };
        let symbols = if number == 0 {
            &first_symbols
        } else {
            &next_symbols
        };
        for (symbol, at, degrees) in symbols {
            place(symbol, &sheet, at.clone(), *degrees)?;
        }
        draw_rows(page, number, &sheet)?;
    }
    Ok(())
}

// ───── Номера позиций ─────

/// Записывает номера позиций в состав модели, чтобы выноски читали те же числа.
fn number_items(spec: &Spec, rows: &[(String, u64)]) -> Result<(), PluginError> {
    let positions: Vec<(u64, u64)> = {
        let written = |item: &str| {
            spec.groups
                .iter()
                .flat_map(|g| &g.rows)
                .find(|r| r.item == item)
                .and_then(|r| r.position)
        };
        // Строки без позиции получают номера после последней, чтобы не было повторов.
        let mut next = spec
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .filter_map(|r| r.position)
            .max()
            .unwrap_or(0);
        rows.iter()
            .map(|(item, old)| {
                let new = written(item).unwrap_or_else(|| {
                    next += 1;
                    next
                });
                (*old, u64::from(new))
            })
            .collect()
    };
    let set = |row: u64, item: u64| {
        host_run(
            "assembly.bom.item.set",
            json!({"levels": "top", "row": row.to_string(), "item": item}),
        )
    };
    // В два прохода: сначала на свободные номера, чтобы строки не путались.
    for &(old, new) in &positions {
        set(old, 1000 + new)?;
    }
    for &(_, new) in &positions {
        set(1000 + new, new)?;
    }
    Ok(())
}

// ───── Команда ─────

/// Документы раздела «Документация»: выбранное в окне запоминается в модели.
fn documents(root: &Value, params: &Value) -> Result<Vec<Document>, PluginError> {
    let format = params["assembly_drawing"].as_str().unwrap_or("");
    if format.is_empty() {
        return Ok(bom_import::documents(root));
    }
    let list = if format == "-" {
        Vec::new()
    } else {
        vec![Document {
            code: "СБ".into(),
            format: format.into(),
            name: "Сборочный чертеж".into(),
        }]
    };
    let stored: Vec<Value> = list
        .iter()
        .map(|d| json!({"code": d.code, "format": d.format, "name": d.name}))
        .collect();
    let mut values = Map::new();
    values.insert(PROPERTY.into(), json!({ "documents": stored }));
    host_run("document.metadata.set", json!({ "values": values }))?;
    Ok(list)
}

pub fn run(params: &Value) -> Result<Value, PluginError> {
    if !is_assembly()? {
        return Err(invalid("design", NOT_ASSEMBLY));
    }
    let root = host_run("document.metadata", json!({}))?;
    let top = host_run("assembly.bom", json!({"levels": "top"}))?;
    let all = host_run("assembly.bom", json!({"levels": "all"}))?;
    let inspected = open_drawing()?;
    let documents = documents(&root, params)?;
    let import = bom_import::import(&top, &all, &root, &documents);
    let spec = gost_core::spec::build(&import.assembly);
    let (pages, layout) = sheet::layout(&spec);
    let logged = super::documents::has_log()?;
    draw(&inspected, &pages)?;
    if logged {
        super::documents::add_log()?;
    }
    if params["number_items"] == true {
        number_items(&spec, &import.rows)?;
    }

    // Сначала то, без чего документ неверен.
    let mut findings: Vec<_> = import
        .findings
        .iter()
        .chain(&spec.findings)
        .chain(&layout)
        .collect();
    findings.sort_by_key(|f| f.severity != gost_model::Severity::Error);
    let findings: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
    let rows: usize = spec.groups.iter().map(|g| g.rows.len()).sum();
    let mut message = format!(
        "Спецификация готова: строк {rows}, листов {}. Открыть: кнопка слева сверху, «Чертёж».",
        pages.len()
    );
    if !findings.is_empty() {
        message.push_str(&format!(" Проверьте ({}):", findings.len()));
        for finding in findings.iter().take(3) {
            message.push_str(&format!(" {finding}."));
        }
    }
    host::say(&message);
    Ok(json!({"message": message, "rows": rows, "sheets": pages.len(), "findings": findings}))
}

// ───── Раздел и формат детали ─────

/// Поля окна «Раздел и формат».
pub fn fields(values: &Value) -> Result<Value, PluginError> {
    let list = host_run("component.list", json!({}))?;
    let parts: Vec<Value> = list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let id = c["id"].as_u64().filter(|&id| id != 0)?;
            Some(json!({"const": id.to_string(), "title": c["name"].as_str().unwrap_or("")}))
        })
        .collect();
    let chosen = values["component"]
        .as_str()
        .and_then(|id| id.parse::<u64>().ok())
        .filter(|&id| id != 0)
        .or_else(|| {
            parts
                .first()
                .and_then(|p| p["const"].as_str()?.parse().ok())
        });
    let Some(chosen) = chosen else {
        return Err(invalid("component", "в модели нет компонентов"));
    };
    let metadata = host_run("component.metadata", json!({"component": chosen}))?;
    let stored = |key: &str| {
        metadata["properties"][key]
            .as_str()
            .unwrap_or("")
            .to_owned()
    };
    Ok(json!({
        "component": {"choices": parts, "default": chosen.to_string()},
        "section": {"default": stored("Раздел")},
        "format": {"default": stored("Формат")},
        "note": {"default": stored("Примечание")},
    }))
}

/// Записывает «Раздел», «Формат» и «Примечание» в свойства детали.
pub fn set(params: &Value) -> Result<Value, PluginError> {
    let Some(component) = params["component"]
        .as_str()
        .and_then(|id| id.parse::<u64>().ok())
    else {
        return Err(invalid("component", "выберите деталь"));
    };
    let section = params["section"].as_str().unwrap_or("");
    if !section.is_empty() && !SECTIONS.iter().any(|s| s.title() == section) {
        return Err(invalid("section", "такого раздела в ГОСТ нет"));
    }
    let metadata = host_run("component.metadata", json!({"component": component}))?;
    let mut properties = metadata["properties"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (field, key) in [
        ("section", "Раздел"),
        ("format", "Формат"),
        ("note", "Примечание"),
    ] {
        // Английские имена тех же свойств не должны спорить с записанным.
        if params[field].is_string() {
            properties.remove(field);
        }
        match params[field].as_str().map(str::trim) {
            Some("") => {
                properties.remove(key);
            }
            Some(value) => {
                properties.insert(key.into(), value.into());
            }
            None => {}
        }
    }
    host_run(
        "component.metadata.set",
        json!({"component": component, "properties": properties}),
    )?;
    let message = "Записано. Нажмите «Спецификация», чтобы обновить лист.";
    host::say(message);
    Ok(json!({ "message": message }))
}
