//! Ведомость покупных изделий, лист регистрации изменений, титульный лист и лист утверждения.
//!
//! Как и спецификация, это чертежи в рамке ГОСТ: таблица чертится значками. Первый и следующие
//! листы получают свои основные надписи, номера и число листов SolidCraft считает сам.

use gost_core::documents::{self, DocPage, Title};
use gost_core::sheet::{Align, Text};
use gost_core::title_block::{Form, Line};
use gost_solidcraft::bom_import;
use gost_solidcraft::template::{PAPERS, Paper, template};
use serde_json::{Map, Value, json};

use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::user_storage;
use crate::host::{self, invalid, run as host_run};

pub const PURCHASED: &str = "Ведомость покупных";
pub const SPECIFICATIONS: &str = "Ведомость спецификаций";
pub const REFERENCES: &str = "Ведомость ссылочных";
/// Пояснительная записка: текст в ней набирают руками, заново она не чертится.
pub const NOTE: &str = "Пояснительная записка";
pub const TITLE: &str = "Титульный лист";
pub const APPROVAL: &str = "Лист утверждения";
/// Лист регистрации изменений внутри чертежа документа.
const LOG_SHEET: &str = "Лист регистрации изменений";
/// Набранное для титульного листа: в настройках пользователя, министерство и фамилии повторяются.
const KEY: &str = "title-page";
const OURS: &str = "gost_";
const TEXTS: usize = 64;

/// Чертежи, в которых спецификацию не чертят.
pub fn is_other(name: &str) -> bool {
    [PURCHASED, SPECIFICATIONS, REFERENCES, NOTE, TITLE, APPROVAL].contains(&name)
}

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

fn put(
    name: &str,
    pieces: Vec<Value>,
    sheet: &Value,
    at: Value,
    degrees: f64,
) -> Result<(), PluginError> {
    if pieces.is_empty() {
        return Ok(());
    }
    let symbol = host_run(
        "drawing.symbol.define",
        json!({"name": name, "pieces": pieces}),
    )?["symbol"]
        .clone();
    place(&symbol, sheet, at, degrees)
}

fn place(symbol: &Value, sheet: &Value, at: Value, degrees: f64) -> Result<(), PluginError> {
    host_run(
        "drawing.symbol.place",
        json!({"symbol": symbol, "anchor": {"sheet": sheet}, "at": at, "angle": degrees}),
    )?;
    Ok(())
}

/// Значки рамки из шаблона (`only`: только с таким началом имени): определяет их один раз.
fn frame(made: &Value, suffix: &str, only: &str) -> Result<Vec<(Value, Value, f64)>, PluginError> {
    let mut placed = Vec::new();
    for symbol in made["symbols"].as_array().into_iter().flatten() {
        let name = symbol["name"].as_str().unwrap_or(OURS);
        let Some(at) = made["placed_symbols"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["symbol"] == symbol["id"])
        else {
            continue;
        };
        if !name.starts_with(only) {
            continue;
        }
        let pieces = symbol["pieces"].clone();
        let defined = host_run(
            "drawing.symbol.define",
            json!({"name": format!("{name}{suffix}"), "pieces": pieces}),
        )?["symbol"]
            .clone();
        placed.push((
            defined,
            at["at"].clone(),
            at["angle"].as_f64().unwrap_or(0.0).to_degrees(),
        ));
    }
    Ok(placed)
}

/// Линии и тексты одного листа.
fn page(doc: &DocPage, number: usize, sheet: &Value) -> Result<(), PluginError> {
    let page = &doc.page;
    let lines: Vec<Value> = page
        .grid
        .iter()
        .chain(&page.underlines)
        .map(stroke)
        .collect();
    put(
        &format!("gost_doc_{number}_grid"),
        lines,
        sheet,
        json!([0.0, 0.0]),
        0.0,
    )?;
    for (part, texts) in page.texts.chunks(TEXTS).enumerate() {
        let pieces = texts.iter().map(|t| written(t, t.at)).collect();
        put(
            &format!("gost_doc_{number}_{part}"),
            pieces,
            sheet,
            json!([0.0, 0.0]),
            0.0,
        )?;
    }
    // Повёрнутые подписи: в значке лежат боком, значок повёрнут на 90°.
    for (part, texts) in doc.vertical.chunks(TEXTS).enumerate() {
        let pieces = texts
            .iter()
            .map(|t| written(t, [t.at[1], -t.at[0]]))
            .collect();
        put(
            &format!("gost_doc_{number}_v{part}"),
            pieces,
            sheet,
            json!([0.0, 0.0]),
            90.0,
        )?;
    }
    Ok(())
}

/// Открывает чертёж с таким именем или делает новый. Отдаёт `drawing.inspect`.
fn drawing(name: &str) -> Result<Value, PluginError> {
    let list = host_run("drawing.list", json!({}))?;
    let found = list["drawings"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["name"] == name);
    match found {
        Some(one) if one["open"] == true => {}
        Some(one) => super::mass::open(&one["id"])?,
        None => {
            let own = json!({ "template": "grant:templates/gost-a4.json" });
            if host_run("drawing.create", own).is_err() {
                host_run("drawing.create", json!({}))?;
            }
            host_run("drawing.set", json!({ "name": name }))?;
        }
    }
    host_run("drawing.inspect", json!({}))
}

fn size(paper: Paper) -> (Value, &'static str) {
    let orientation = if paper.width > paper.height {
        "landscape"
    } else {
        "portrait"
    };
    (json!({ "standard": paper.code }), orientation)
}

/// Графы для следующих листов: в форме 2а из наших есть только обозначение.
fn next_cells(cells: &Map<String, Value>) -> Map<String, Value> {
    cells
        .iter()
        .filter(|(key, _)| key.as_str() == "designation")
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// Чертит листы документа заново. `overrides`: тексты граф основной надписи.
fn draw(
    inspected: &Value,
    paper: Paper,
    pages: &[DocPage],
    stamped: bool,
    overrides: &Map<String, Value>,
) -> Result<(), PluginError> {
    let sheets = own_sheets(inspected);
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
        if redrawn(symbol) {
            host_run(
                "drawing.symbol.delete",
                json!({"symbol": symbol["id"], "placements": "delete"}),
            )?;
        }
    }
    let form = if stamped { Form::Text } else { Form::Next };
    let first_made = template(paper, form);
    let next_made = template(paper, Form::Next);
    host_run(
        "drawing.set",
        json!({"font": first_made["font"], "line_group": first_made["line_group"]}),
    )?;
    let (standard, orientation) = size(paper);
    let mut params = json!({"sheet": first["id"], "name": "Лист 1", "size": standard,
        "orientation": orientation, "title_block": null,
        "margins": {"left_mm": 20.0, "right_mm": 5.0, "top_mm": 5.0, "bottom_mm": 5.0}});
    if stamped {
        params["title_block"] = first_made["sheets"][0]["title_block"].clone();
        params["title_block_overrides"] = overrides.clone().into();
    }
    host_run("drawing.sheet.set", params)?;
    // У листа без основной надписи из шаблона берутся только графы на поле подшивки.
    let only = if stamped { OURS } else { "gost_graphs_19_23" };
    let first_symbols = frame(&first_made, "", only)?;
    let mut next_symbols = Vec::new();
    let mut last = first["id"].clone();
    for (number, doc) in pages.iter().enumerate() {
        let sheet = if number == 0 {
            first["id"].clone()
        } else {
            if number == 1 {
                next_symbols = frame(&next_made, "_next", only)?;
            }
            let (standard, orientation) = size(paper);
            let mut params = json!({"name": format!("Лист {}", number + 1), "size": standard,
                "orientation": orientation, "after": last,
                "title_block": next_made["sheets"][0]["title_block"],
                "title_block_overrides": next_cells(overrides)});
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
        page(doc, number, &sheet)?;
        last = sheet;
    }
    keep_log(inspected, overrides)
}

// ───── Лист регистрации изменений ─────

fn log_sheet(inspected: &Value) -> Option<&Value> {
    inspected["sheets"]
        .as_array()?
        .iter()
        .find(|s| s["name"] == LOG_SHEET)
}

// Лист регистрации это журнал: при переделке документа его самого и всё на нём не трогают.
// Новые листы встают перед ним, номера листов SolidCraft пересчитывает сам.

/// Листы, которые документ чертит заново: все, кроме листа регистрации.
pub fn own_sheets(inspected: &Value) -> Vec<Value> {
    inspected["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["name"] != LOG_SHEET)
        .cloned()
        .collect()
}

/// Значок GostKit, который переделка документа чертит заново (не с листа регистрации).
pub fn redrawn(symbol: &Value) -> bool {
    symbol["name"]
        .as_str()
        .is_some_and(|n| n.starts_with(OURS) && !n.ends_with("_log"))
}

/// Обновляет обозначение в надписи листа регистрации. Остальные графы остаются как были.
fn keep_log(inspected: &Value, cells: &Map<String, Value>) -> Result<(), PluginError> {
    let new = next_cells(cells);
    let Some(log) = log_sheet(inspected).filter(|_| !new.is_empty()) else {
        return Ok(());
    };
    let mut all = log["title_block_overrides"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    all.extend(new);
    host_run(
        "drawing.sheet.set",
        json!({"sheet": log["id"], "title_block_overrides": all}),
    )?;
    Ok(())
}

/// Добавляет лист регистрации последним листом открытого чертежа (ГОСТ Р 2.503, п. Б.5).
pub fn add_log() -> Result<(), PluginError> {
    let inspected = host_run("drawing.inspect", json!({}))?;
    let Some(first) = inspected["sheets"].get(0) else {
        return Err(invalid("drawing", "в чертеже нет листов"));
    };
    if log_sheet(&inspected).is_some() {
        return Ok(());
    }
    let [a4, ..] = PAPERS;
    let made = template(a4, Form::Next);
    let mut params = json!({"name": LOG_SHEET, "size": {"standard": "a4"}, "orientation": "portrait",
        "title_block": made["sheets"][0]["title_block"]});
    if first["documents"].is_object() {
        params["documents"] = first["documents"].clone();
    }
    if let Some(cells) = first["title_block_overrides"].as_object() {
        params["title_block_overrides"] = next_cells(cells).into();
    }
    let sheet = host_run("drawing.sheet.add", params)?["sheet"].clone();
    // Значки прежнего листа регистрации, если его удалили руками.
    for symbol in inspected["symbols"].as_array().into_iter().flatten() {
        if symbol["name"].as_str().is_some_and(|n| n.ends_with("_log")) {
            host_run(
                "drawing.symbol.delete",
                json!({"symbol": symbol["id"], "placements": "delete"}),
            )?;
        }
    }
    for (symbol, at, degrees) in frame(&made, "_log", OURS)? {
        place(&symbol, &sheet, at, degrees)?;
    }
    let doc = documents::change_log();
    let lines: Vec<Value> = doc.page.grid.iter().map(stroke).collect();
    put("gost_grid_log", lines, &sheet, json!([0.0, 0.0]), 0.0)?;
    for (part, texts) in doc.page.texts.chunks(TEXTS).enumerate() {
        let pieces = texts.iter().map(|t| written(t, t.at)).collect();
        put(
            &format!("gost_text{part}_log"),
            pieces,
            &sheet,
            json!([0.0, 0.0]),
            0.0,
        )?;
    }
    Ok(())
}

pub fn change_log() -> Result<Value, PluginError> {
    let list = host_run("drawing.list", json!({}))?;
    let open = list["drawings"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["open"] == true);
    let message = match open {
        Some(one) if one["name"] != TITLE && one["name"] != APPROVAL => {
            if log_sheet(&host_run("drawing.inspect", json!({}))?).is_some() {
                "Лист регистрации изменений в этом чертеже уже есть.".to_owned()
            } else {
                add_log()?;
                "Лист регистрации изменений добавлен последним листом.".to_owned()
            }
        }
        _ => "Откройте чертёж документа (например, спецификацию) и нажмите ещё раз.".to_owned(),
    };
    host::say(&message);
    Ok(json!({ "message": message }))
}

// ───── Ведомость покупных изделий ─────

/// Графы основной надписи: обозначение с кодом документа и наименование с его названием.
fn stamp(root: &Value, code: &str, title: &str) -> Map<String, Value> {
    let mut cells = Map::new();
    let text = |key: &str| root["properties"][key].as_str().unwrap_or("").trim();
    let designation = text("part_number");
    if !designation.is_empty() {
        cells.insert("designation".into(), format!("{designation} {code}").into());
    }
    cells.insert(
        "name".into(),
        format!("{}\n{title}", text("description")).trim().into(),
    );
    cells
}

/// Ведомости по составу сборки: покупных, спецификаций и ссылочных документов.
pub fn lists(params: &Value) -> Result<Value, PluginError> {
    let kind = params["kind"].as_str().unwrap_or("vp");
    let (name, code, title) = match kind {
        "vs" => (SPECIFICATIONS, "ВС", "Ведомость спецификаций"),
        "vd" => (REFERENCES, "ВД", "Ведомость ссылочных документов"),
        _ => (PURCHASED, "ВП", "Ведомость покупных изделий"),
    };
    if !super::spec::is_assembly()? {
        let message = format!("{name} делается для сборки. Откройте сборку и нажмите ещё раз.");
        host::say(&message);
        return Ok(json!({ "message": message }));
    }
    let root = host_run("document.metadata", json!({}))?;
    let all = host_run("assembly.bom", json!({"levels": "all"}))?;
    let [a4, a3, ..] = PAPERS;
    let mut notes = Vec::new();
    let (paper, pages) = match kind {
        "vs" => {
            let items = bom_import::specifications(&all, &root);
            if items.is_empty() {
                notes.push("Сборочных единиц со своими спецификациями не нашлось".to_owned());
            }
            let own = |key: &str| root["properties"][key].as_str().unwrap_or("").trim();
            (
                a3,
                documents::spec_list((own("part_number"), own("description")), &items),
            )
        }
        "vd" => {
            let mut found = bom_import::referenced_documents(&all, &root);
            found.extend(written_references()?);
            let pages = documents::ref_list(&found, params["foreign"] == true);
            notes.push("Наименования документов впишите сами".to_owned());
            (a4, pages)
        }
        _ => {
            let (items, findings) = bom_import::purchases(&all, &root);
            if items.is_empty() {
                notes.push("Покупных изделий в сборке не нашлось".to_owned());
            }
            notes.extend(findings.into_iter().take(3).map(|f| f.message));
            (a3, documents::purchased_list(&items))
        }
    };
    let inspected = drawing(name)?;
    let cells = stamp(&root, code, title);
    draw(&inspected, paper, &pages, true, &cells)?;
    let mut message = format!(
        "{name}: готово, листов {}. Открыть: кнопка слева сверху, «Чертёж».",
        pages.len()
    );
    for note in notes {
        message.push_str(&format!(" {note}."));
    }
    host::say(&message);
    Ok(json!({"message": message, "sheets": pages.len()}))
}

/// Тексты надписей листа сверху вниз.
fn notes_of(sheet: &Value) -> Result<Vec<String>, PluginError> {
    let mut notes = Vec::new();
    for id in sheet["notes"].as_array().into_iter().flatten() {
        let note = host_run("drawing.note.inspect", json!({ "note": id }))?;
        let text = note["text"].as_str().unwrap_or("").to_owned();
        notes.push((note["record"]["at"][1].as_f64().unwrap_or(0.0), text));
    }
    notes.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(notes.into_iter().map(|(_, text)| text).collect())
}

/// Ссылки на стандарты из надписей всех чертежей изделия: технические требования и записка.
fn written_references() -> Result<Vec<String>, PluginError> {
    let list = host_run("drawing.list", json!({}))?;
    let mut found = Vec::new();
    for drawing in list["drawings"].as_array().into_iter().flatten() {
        if drawing["name"] == REFERENCES {
            continue;
        }
        super::mass::open(&drawing["id"])?;
        let inspected = host_run("drawing.inspect", json!({}))?;
        for sheet in inspected["sheets"].as_array().into_iter().flatten() {
            for text in notes_of(sheet)? {
                found.extend(bom_import::standards_in(&text));
            }
        }
    }
    Ok(found)
}

// ───── Пояснительная записка ─────

/// Лист с содержанием: первый лист записки.
const CONTENTS: &str = "Содержание";

/// Делает или обновляет содержание записки по заголовкам в её надписях (ГОСТ Р 2.105-2019,
/// п. 6.2).
fn table_of_contents() -> Result<Value, PluginError> {
    let exists = host_run("drawing.list", json!({}))?["drawings"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|d| d["name"] == NOTE);
    if !exists {
        let message = "Сначала сделайте пояснительную записку, потом содержание.";
        host::say(message);
        return Ok(json!({ "message": message }));
    }
    let mut inspected = drawing(NOTE)?;
    if !own_sheets(&inspected).iter().any(|s| s["name"] == CONTENTS) {
        add_contents_sheet(&inspected)?;
        inspected = host_run("drawing.inspect", json!({}))?;
    }
    let sheets = own_sheets(&inspected);
    let Some(contents_sheet) = sheets.iter().find(|s| s["name"] == CONTENTS) else {
        return Err(invalid("drawing", "в чертеже нет листа содержания"));
    };
    let mut entries = Vec::new();
    for (number, sheet) in sheets.iter().enumerate() {
        if sheet["name"] == CONTENTS {
            continue;
        }
        for text in notes_of(sheet)? {
            if let Some(heading) = documents::heading_of(&text) {
                entries.push((heading, number + 1));
            }
        }
    }
    for symbol in inspected["symbols"].as_array().into_iter().flatten() {
        if symbol["name"]
            .as_str()
            .is_some_and(|n| n.starts_with("gost_doc_"))
        {
            host_run(
                "drawing.symbol.delete",
                json!({"symbol": symbol["id"], "placements": "delete"}),
            )?;
        }
    }
    let (doc, left_out) = documents::contents(&entries);
    page(&doc, 0, &contents_sheet["id"])?;
    let mut message = format!(
        "Содержание записки готово: заголовков {}. После правки текста нажмите ещё раз.",
        entries.len()
    );
    if left_out > 0 {
        message.push_str(&format!(" Не вошло на лист: {left_out}."));
    }
    if sheets.len() <= 24 {
        message.push_str(" По ГОСТ оно обычно нужно, когда листов больше 24.");
    }
    host::say(&message);
    Ok(json!({"message": message, "entries": entries.len()}))
}

/// Ставит перед первым листом записки новый с основной надписью формы 2; прежний первый
/// получает форму 2а.
fn add_contents_sheet(inspected: &Value) -> Result<(), PluginError> {
    let sheets = own_sheets(inspected);
    let Some(first) = sheets.first() else {
        return Err(invalid("drawing", "в чертеже нет листов"));
    };
    let [a4, ..] = PAPERS;
    let first_made = template(a4, Form::Text);
    let next_made = template(a4, Form::Next);
    let cells = first["title_block_overrides"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut params = json!({"name": CONTENTS, "size": {"standard": "a4"},
        "orientation": "portrait", "title_block": first_made["sheets"][0]["title_block"],
        "title_block_overrides": cells});
    if first["documents"].is_object() {
        params["documents"] = first["documents"].clone();
    }
    let added = host_run("drawing.sheet.add", params)?["sheet"].clone();
    // Прежний первый лист: значки рамки и надпись последующего листа.
    for placement in inspected["placed_symbols"].as_array().into_iter().flatten() {
        let ours = inspected["symbols"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|s| {
                // Только рамка из шаблона: значки, поставленные на лист человеком, остаются.
                s["id"] == placement["symbol"]
                    && s["name"].as_str().is_some_and(|n| {
                        next_made["symbols"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .chain(first_made["symbols"].as_array().into_iter().flatten())
                            .filter_map(|made| made["name"].as_str())
                            .any(|made| n.starts_with(made))
                    })
            });
        if ours && placement["anchor"]["sheet"] == first["id"] {
            host_run(
                "drawing.symbol.placed.delete",
                json!({ "placement": placement["id"] }),
            )?;
        }
    }
    host_run(
        "drawing.sheet.set",
        json!({"sheet": first["id"], "title_block": next_made["sheets"][0]["title_block"],
            "title_block_overrides": next_cells(&cells)}),
    )?;
    for (made, suffix, sheet) in [
        (&first_made, "_toc", &added),
        (&next_made, "_second", &first["id"]),
    ] {
        for (symbol, at, degrees) in frame(made, suffix, OURS)? {
            place(&symbol, sheet, at, degrees)?;
        }
    }
    let mut order = vec![added.clone()];
    order.extend(
        inspected["sheets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| s["id"].clone()),
    );
    host_run("drawing.sheet.reorder", json!({ "sheets": order }))?;
    Ok(())
}

/// Разделы записки (ГОСТ Р 2.106-2019, п. 4.10.2).
const SECTIONS: [&str; 7] = [
    "1 Введение",
    "2 Наименование и область применения проектируемого изделия",
    "3 Техническая характеристика",
    "4 Описание и обоснование выбранной конструкции",
    "5 Расчеты, подтверждающие работоспособность и надежность конструкции",
    "6 Описание организации работ с применением разрабатываемого изделия",
    "7 Ожидаемые технико-экономические показатели",
];

fn blank(form: Form) -> DocPage {
    DocPage {
        page: gost_core::sheet::Page {
            form,
            grid: Vec::new(),
            texts: Vec::new(),
            underlines: Vec::new(),
        },
        vertical: Vec::new(),
    }
}

/// Первое нажатие делает записку (формы 9 и 9а), следующие добавляют по чистому листу.
fn note() -> Result<Value, PluginError> {
    let root = host_run("document.metadata", json!({}))?;
    // Смотрим до открытия: у нового чертежа из шаблона значки GostKit уже есть.
    let started = host_run("drawing.list", json!({}))?["drawings"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|d| d["name"] == NOTE);
    let Ok(inspected) = drawing(NOTE) else {
        let message = "Сначала откройте деталь или сборку и нажмите ещё раз.";
        host::say(message);
        return Ok(json!({ "message": message }));
    };
    let message = if started {
        add_page(&inspected)?;
        "В пояснительную записку добавлен лист."
    } else {
        let [a4, ..] = PAPERS;
        let cells = stamp(&root, "ПЗ", "Пояснительная записка");
        let pages = [blank(Form::Text), blank(Form::Next)];
        draw(&inspected, a4, &pages, true, &cells)?;
        let drawn = host_run("drawing.inspect", json!({}))?;
        let first = drawn["sheets"][0]["id"].clone();
        for (number, section) in SECTIONS.iter().enumerate() {
            // Абзацный отступ 15 мм от рамки (ГОСТ Р 2.105-2019, п. 5.1.4), заголовки крупнее
            // текста (п. 6.6.2); полужирного начертания у шрифта ГОСТ в SolidCraft нет.
            let at = [35.0, 280.0 - 32.0 * number as f64];
            host_run(
                "drawing.note.add",
                json!({"anchor": {"sheet": first}, "at": at, "content": section,
                    "cap_mm": 5.0, "wrap_mm": 165.0}),
            )?;
        }
        "Пояснительная записка готова: разделы можно править прямо на листе."
    };
    host::say(message);
    Ok(json!({ "message": message }))
}

/// Чистый следующий лист записки: перед листом регистрации, если он есть.
fn add_page(inspected: &Value) -> Result<(), PluginError> {
    let sheets = own_sheets(inspected);
    let (Some(first), Some(last)) = (sheets.first(), sheets.last()) else {
        return Err(invalid("drawing", "в чертеже нет листов"));
    };
    let [a4, ..] = PAPERS;
    let made = template(a4, Form::Next);
    let mut params = json!({"name": format!("Лист {}", sheets.len() + 1),
        "size": {"standard": "a4"}, "orientation": "portrait", "after": last["id"],
        "title_block": made["sheets"][0]["title_block"]});
    if first["documents"].is_object() {
        params["documents"] = first["documents"].clone();
    }
    if let Some(cells) = first["title_block_overrides"].as_object() {
        params["title_block_overrides"] = next_cells(cells).into();
    }
    let sheet = host_run("drawing.sheet.add", params)?["sheet"].clone();
    let suffix = format!("_p{}", sheets.len() + 1);
    for (symbol, at, degrees) in frame(&made, &suffix, OURS)? {
        place(&symbol, &sheet, at, degrees)?;
    }
    Ok(())
}

// ───── Титульный лист и лист утверждения ─────

/// Поля окна: имя и значение при первом открытии.
const FIELDS: [(&str, &str); 10] = [
    ("ministry", ""),
    ("organization", ""),
    ("agree_post", ""),
    ("agree_name", ""),
    ("approve_post", ""),
    ("approve_name", ""),
    ("document_name", "Пояснительная записка"),
    ("code", "ПЗ"),
    ("developer", ""),
    ("norm_controller", ""),
];

pub fn fields(_values: &Value) -> Result<Value, PluginError> {
    let stored: Value = user_storage::get(KEY)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let mut reply = Map::new();
    for (field, first) in FIELDS {
        // До 0.1.2 поле звалось `document`, но это имя занято у SolidCraft, и ИИ не мог его задать.
        let old = (field == "document_name").then(|| stored["document"].as_str());
        let value = stored[field].as_str().or(old.flatten()).unwrap_or(first);
        reply.insert(field.into(), json!({ "default": value }));
    }
    let year = stored["year"].as_str().unwrap_or("");
    reply.insert("year".into(), json!({ "default": year }));
    Ok(Value::Object(reply))
}

pub fn title(params: &Value) -> Result<Value, PluginError> {
    if params["kind"] == "pz" {
        return note();
    }
    if params["kind"] == "toc" {
        return table_of_contents();
    }
    let text = |key: &str| params[key].as_str().unwrap_or("").trim().to_owned();
    let lu = params["kind"] == "lu";
    let root = host_run("document.metadata", json!({}))?;
    let property = |key: &str| {
        root["properties"][key]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let mut stored: Map<String, Value> = FIELDS
        .iter()
        .map(|(field, _)| ((*field).to_owned(), text(field).into()))
        .collect();
    stored.insert("year".into(), text("year").into());
    user_storage::set(KEY, &Value::Object(stored).to_string())?;

    let title = Title {
        lu,
        ministry: text("ministry"),
        organization: text("organization"),
        agree_post: text("agree_post"),
        agree_name: text("agree_name"),
        approve_post: text("approve_post"),
        approve_name: text("approve_name"),
        product: property("description"),
        document: text("document_name"),
        designation: format!("{} {}", property("part_number"), text("code"))
            .trim()
            .to_owned(),
        developer: text("developer"),
        norm_controller: text("norm_controller"),
        year: text("year"),
    };
    let name = if lu { APPROVAL } else { TITLE };
    // Пустой модели SolidCraft чертежа не даёт.
    let Ok(inspected) = drawing(name) else {
        let message = "Сначала откройте деталь или сборку и нажмите ещё раз.";
        host::say(message);
        return Ok(json!({ "message": message }));
    };
    let [a4, ..] = PAPERS;
    draw(
        &inspected,
        a4,
        &[documents::title_page(&title)],
        false,
        &Map::new(),
    )?;
    let message = format!("{name} готов. Открыть: кнопка слева сверху, «Чертёж».");
    host::say(&message);
    Ok(json!({ "message": message }))
}
