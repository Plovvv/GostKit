//! «Технические требования»: пункты из окна встают одним текстом над основной надписью
//! первого листа (ГОСТ Р 2.316-2023, 6.2 и 6.11).
//!
//! Выбор хранится в свойствах детали под `ru.gostkit`, там же номер поставленной заметки:
//! повторная запись переписывает её, а не добавляет вторую.

use super::phrases;
use super::reference;
use super::title::{self, Model, Part};
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::requirements::Requirements;
use serde_json::{Map, Value, json};

const CHOICES: &str = "requirements";
const NOTES: &str = "requirement_notes";
const CAP: f64 = 5.0;
/// Шаг строк заметки SolidCraft в высотах шрифта.
const PITCH: f64 = 10.0 / 7.0;
/// Поле листа справа и снизу от основной надписи, мм.
const FRAME: f64 = 5.0;
/// Ширина основной надписи, отступ текста от её краёв и ширина строки, мм. Колонка не шире
/// 185 мм (6.3).
const BLOCK: f64 = 185.0;
const INDENT: f64 = 5.0;
const WRAP: f64 = BLOCK - INDENT - 3.0;
/// Просвет над основной надписью, мм.
const GAP: f64 = 8.0;

const FLAGS: [&str; 4] = [
    "reference_sizes",
    "sizes_from_model",
    "through_holes",
    "sharp_edges",
];
const TEXTS: [&str; 10] = [
    "hardness",
    "tolerances",
    "radius",
    "coating",
    "custom1",
    "custom2",
    "custom3",
    "custom4",
    "custom5",
    "custom6",
];

fn choices(values: &Value) -> Requirements {
    let flag = |name: &str| values[name] == true;
    let text = |name: &str| values[name].as_str().unwrap_or("").to_string();
    Requirements {
        hardness: text("hardness"),
        reference_sizes: flag("reference_sizes"),
        single_reference: false,
        sizes_from_model: flag("sizes_from_model"),
        tolerances: text("tolerances"),
        radius: text("radius"),
        through_holes: flag("through_holes"),
        sharp_edges: flag("sharp_edges"),
        coating: text("coating"),
        custom: (1..=6).map(|i| text(&format!("custom{i}"))).collect(),
    }
}

/// Свои пункты с подставленным типовым текстом: пустое поле берёт фразу из списка.
fn picked(chosen: &mut Map<String, Value>, params: &Value) {
    for i in 1..=6 {
        let name = format!("custom{i}");
        let typed = params[&name].as_str().is_some_and(|t| !t.trim().is_empty());
        let phrase = params[format!("phrase{i}")].as_str().unwrap_or("");
        if !typed && !phrase.is_empty() {
            chosen.insert(name, phrase.into());
        }
    }
}

/// Заполняет окно тем, что записано в прошлый раз.
pub fn fields(values: &Value) -> Result<Value, PluginError> {
    let model = Model::read()?;
    let part = Part::read(&model, title::chosen(values))?;
    let mut reply = Map::new();
    reply.insert("component".into(), json!({ "choices": model.parts() }));
    let stored = &part.stored_value(CHOICES);
    for name in FLAGS {
        reply.insert(name.into(), json!({ "default": stored[name] == true }));
    }
    for name in TEXTS {
        let text = stored[name].as_str().unwrap_or("");
        reply.insert(name.into(), json!({ "default": text }));
    }
    // Выбранная из списка фраза сразу видна в поле пункта, там её можно поправить.
    let library = phrases::load()?;
    let choices = phrases::choices(&library, "—");
    for i in 1..=6 {
        let list = format!("phrase{i}");
        let phrase = values[&list].as_str().unwrap_or("");
        if !phrase.is_empty() {
            reply.insert(format!("custom{i}"), json!({ "default": phrase }));
        }
        reply.insert(list, json!({ "choices": choices }));
    }
    // Следующий пункт появляется, когда заполнен предыдущий: пустые поля не мешают.
    let filled = |i: usize| {
        let custom = format!("custom{i}");
        let text = values.get(&custom).unwrap_or(&stored[&custom]);
        [text, &values[format!("phrase{i}")]]
            .iter()
            .any(|v| v.as_str().is_some_and(|t| !t.trim().is_empty()))
    };
    for i in 2..=6 {
        let visible = filled(i - 1) || (i..=6).any(filled);
        for name in [format!("phrase{i}"), format!("custom{i}")] {
            let field = reply.entry(name).or_insert_with(|| json!({}));
            field["visible"] = visible.into();
        }
    }
    Ok(Value::Object(reply))
}

/// Наименьшие и наибольшие `x`, `y` текста заметки на листе, мм.
fn text_box(layout: &Value) -> Option<[f64; 4]> {
    let corners = layout["text_box"].as_array()?;
    let side = |i: usize, pick: fn(f64, f64) -> f64| {
        corners.iter().filter_map(|c| c[i].as_f64()).reduce(pick)
    };
    Some([
        side(0, f64::min)?,
        side(1, f64::min)?,
        side(0, f64::max)?,
        side(1, f64::max)?,
    ])
}

/// Залезает ли текст на какой-нибудь вид листа.
fn over_view(text: [f64; 4], sheet: &Value) -> Result<bool, PluginError> {
    for view in sheet["views"].as_array().into_iter().flatten() {
        let info = host::run("drawing.view.inspect", json!({ "view": view["id"] }))?;
        let bounds = &info["boundary_mm"];
        let at = |side: &str, i: usize| bounds[side][i].as_f64();
        let (Some(x0), Some(y0), Some(x1), Some(y1)) =
            (at("min", 0), at("min", 1), at("max", 0), at("max", 1))
        else {
            continue;
        };
        if x0 < text[2] && x1 > text[0] && y0 < text[3] && y1 > text[1] {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Что получилось на листе.
#[derive(Default)]
struct Placed {
    sheets: u32,
    over_view: u32,
}

/// Ставит, переписывает или убирает заметку на листе. Возвращает номер заметки, если она есть.
fn place(
    text: Option<&str>,
    old: Option<&str>,
    sheet: &Value,
    placed: &mut Placed,
) -> Result<Option<String>, PluginError> {
    let old = old.filter(|id| {
        sheet["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|n| n == *id)
    });
    let Some(text) = text else {
        if let Some(id) = old {
            host::run("drawing.note.delete", json!({ "note": id }))?;
            placed.sheets += 1;
        }
        return Ok(None);
    };
    let Some(width) = sheet["size_mm"][0].as_f64() else {
        return Ok(old.map(str::to_string));
    };
    // Высота основной надписи: форма 1 или форма 2 у текстовых документов.
    let block = if super::title::form_of(sheet) == Some(gost_core::title_block::Form::Text) {
        40.0
    } else {
        55.0
    };
    let x = width - FRAME - BLOCK + INDENT;
    let bottom = FRAME + block + GAP;
    let lines = text.lines().count() as f64;
    let guess = bottom + lines * CAP * PITCH / 2.0;
    let content = json!([{ "text": text }]);
    let id = match old {
        Some(id) => {
            host::run(
                "drawing.note.edit",
                json!({ "note": id, "set": { "content": content, "at": [x, guess] } }),
            )?;
            id.to_string()
        }
        None => {
            let note = host::run(
                "drawing.note.add",
                json!({
                    "anchor": { "sheet": sheet["id"] },
                    "at": [x, guess],
                    "content": content,
                    "cap_mm": CAP,
                    "wrap_mm": WRAP,
                    "align": "left",
                }),
            )?;
            note["note"].as_str().unwrap_or_default().to_string()
        }
    };
    // Высота текста зависит от переносов: ставим по разложенному тексту, низом на место.
    let info = host::run("drawing.note.inspect", json!({ "note": id }))?;
    if let Some([x0, y0, x1, y1]) = text_box(&info["layout"]) {
        let at = guess + bottom - y0;
        host::run(
            "drawing.note.edit",
            json!({ "note": id, "set": { "at": [x, at] } }),
        )?;
        if over_view([x0, bottom, x1, bottom + y1 - y0], sheet)? {
            placed.over_view += 1;
        }
    }
    placed.sheets += 1;
    Ok(Some(id))
}

/// Записывает выбор в деталь и на первый лист каждого её чертежа.
pub fn run(params: &Value) -> Result<Value, PluginError> {
    let part = Part::read(&Model::read()?, title::chosen(params))?;
    let before = part.stored_value(CHOICES);
    let mut chosen = before.as_object().cloned().unwrap_or_default();
    for name in FLAGS.iter().chain(&TEXTS) {
        if !params[*name].is_null() {
            chosen.insert((*name).into(), params[*name].clone());
        }
    }
    picked(&mut chosen, params);
    if params["remember"] == true {
        let mut library = phrases::load()?;
        let own = (1..=6).filter_map(|i| chosen.get(&format!("custom{i}")));
        for text in own.filter_map(Value::as_str) {
            library.add(text);
        }
        phrases::save(&library)?;
    }
    let mut requirements = choices(&Value::Object(chosen.clone()));
    let text = requirements.text();
    let mut notes = part
        .stored_value(NOTES)
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut placed = Placed::default();

    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let open = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| &d["id"]);
    let mut current = open;
    for drawing in &drawings {
        if current != Some(&drawing["id"]) {
            super::mass::open(&drawing["id"])?;
            current = Some(&drawing["id"]);
        }
        let inspected = host::run("drawing.inspect", json!({}))?;
        let Some(sheet) = inspected["sheets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|sheet| title::documents(&inspected, sheet, part.id))
        else {
            continue;
        };
        // Свой выбор шрифта не трогается, заменяется только встроенный.
        if text.is_some() && inspected["font"] == "" {
            host::run("drawing.set", json!({ "font": super::FONT }))?;
        }
        let key = format!(
            "{}:{}",
            drawing["id"].as_str().unwrap_or_default(),
            sheet["id"].as_str().unwrap_or_default()
        );
        // «Размер» или «Размеры» — по числу размеров со звёздочкой на этом чертеже.
        requirements.single_reference =
            requirements.reference_sizes && reference::count(&inspected, part.id)? == 1;
        let text = requirements.text();
        match place(
            text.as_deref(),
            notes.get(&key).and_then(Value::as_str),
            sheet,
            &mut placed,
        )? {
            Some(id) => notes.insert(key, id.into()),
            None => notes.remove(&key),
        };
    }
    match open {
        Some(id) if current != open => super::mass::open(id)?,
        None if current.is_some() => {
            host::run("drawing.close", json!({}))?;
        }
        _ => {}
    }

    let mut stored = part.metadata[title::STORE]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let was = stored.clone();
    stored.insert(CHOICES.into(), Value::Object(chosen));
    stored.insert(NOTES.into(), Value::Object(notes));
    if stored != was {
        let mut values = Map::new();
        values.insert(title::STORE.into(), Value::Object(stored));
        part.set_metadata(values)?;
    }

    let mut message = if placed.sheets == 0 && text.is_some() {
        "Пункты записаны в деталь. Листов этой детали пока нет: после создания чертежа откройте окно и нажмите «Записать» ещё раз.".to_string()
    } else if text.is_some() {
        format!("Технические требования на листах: {}.", placed.sheets)
    } else {
        format!("Технические требования убраны с листов: {}.", placed.sheets)
    };
    if placed.over_view > 0 {
        message += " Текст залезает на вид: подвиньте вид выше или в сторону.";
    }
    host::say(&message);
    Ok(json!({ "sheets": placed.sheets, "message": message }))
}
