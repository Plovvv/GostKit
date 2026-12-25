//! «Технические требования»: окно вставляет типовые пункты в заметку над основной надписью
//! первого листа (ГОСТ Р 2.316-2023, 6.2 и 6.11). Саму заметку правят щелчком по ней на чертеже,
//! поэтому перед вставкой текст читается с листа и набранное не теряется.
//!
//! Копия текста и номера заметок лежат в свойствах детали под `ru.gostkit`: из 3D-модели
//! требования тоже можно дополнять, даже пока чертежа нет. Шаблоны и свои фразы общие для всех
//! чертежей и лежат в `user-storage`.

use super::phrases;
use super::reference;
use super::title::{self, Model, Part};
use crate::craft::plugin::types::Value as PanelValue;
use crate::craft::plugin::ui::{self, Datum};
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::user_storage;
use crate::host;
use gost_core::requirements as tt;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const TEXT: &str = "requirements_text";
const NOTES: &str = "requirement_notes";
const TEMPLATES: &str = "templates";
/// Приставка значения списка, за которой идёт сама фраза.
const PHRASE: &str = "=";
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

type Templates = BTreeMap<String, Vec<String>>;

fn templates() -> Result<Templates, PluginError> {
    match user_storage::get(TEMPLATES)? {
        Some(text) => serde_json::from_str(&text).map_err(|e| host::invalid(TEMPLATES, e)),
        None => Ok(Templates::new()),
    }
}

fn save_templates(templates: &Templates) -> Result<(), PluginError> {
    let text = serde_json::to_string(templates).map_err(|e| host::invalid(TEMPLATES, e))?;
    user_storage::set(TEMPLATES, &text)
}

/// Списки окна и видимость полей под выбранным пунктом.
pub fn fields(values: &Value) -> Result<Value, PluginError> {
    let model = Model::read()?;
    let mut reply = Map::new();
    reply.insert("component".into(), json!({ "choices": model.parts() }));
    let mut choices = vec![json!({ "const": "", "title": "—" })];
    for (name, title) in tt::KINDS {
        choices.push(json!({ "const": name, "title": title }));
    }
    for phrase in phrases::choices(&phrases::load()?, "—").into_iter().skip(1) {
        let text = phrase["const"].as_str().unwrap_or("");
        choices.push(json!({ "const": format!("{PHRASE}{text}"), "title": phrase["title"] }));
    }
    for i in 1..=2 {
        let kind = values[format!("item{i}")].as_str().unwrap_or("");
        reply.insert(format!("item{i}"), json!({ "choices": choices }));
        let variants: Vec<Value> = tt::variants(kind)
            .into_iter()
            .map(|(name, title)| json!({ "const": name, "title": title }))
            .collect();
        let variant = if variants.is_empty() {
            json!({ "visible": false })
        } else {
            json!({ "visible": true, "choices": variants, "default": variants[0]["const"] })
        };
        reply.insert(format!("variant{i}"), variant);
        let value = match tt::value_hint(kind) {
            Some(hint) => json!({ "visible": true, "hint": hint }),
            None => json!({ "visible": false }),
        };
        reply.insert(format!("value{i}"), value);
    }
    let mut names = vec![json!({ "const": "", "title": "—" })];
    for name in templates()?.keys() {
        names.push(json!({ "const": name, "title": name }));
    }
    let chosen = values["template"].as_str().unwrap_or("");
    reply.insert("template".into(), json!({ "choices": names }));
    reply.insert("forget".into(), json!({ "visible": !chosen.is_empty() }));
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

/// Заметка `id`, если она ещё стоит на листе.
fn on_sheet<'a>(sheet: &Value, id: Option<&'a str>) -> Option<&'a str> {
    id.filter(|id| {
        sheet["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|n| n == *id)
    })
}

/// Ставит, переписывает или убирает заметку на листе. Возвращает номер заметки, если она есть.
fn place(
    text: Option<&str>,
    old: Option<&str>,
    sheet: &Value,
    placed: &mut Placed,
) -> Result<Option<String>, PluginError> {
    let old = on_sheet(sheet, old);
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

/// Первый лист детали на каждом чертеже, по очереди; открытый чертёж идёт первым и остаётся
/// открытым.
fn each_sheet(
    part: u64,
    mut visit: impl FnMut(&str, &Value, &Value) -> Result<(), PluginError>,
) -> Result<(), PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let mut drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    drawings.sort_by_key(|d| d["open"] != true);
    let open = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| d["id"].clone());
    let mut current = open.clone();
    for drawing in &drawings {
        if current.as_ref() != Some(&drawing["id"]) {
            super::mass::open(&drawing["id"])?;
            current = Some(drawing["id"].clone());
        }
        let inspected = host::run("drawing.inspect", json!({}))?;
        let Some(sheet) = inspected["sheets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|sheet| title::documents(&inspected, sheet, part))
        else {
            continue;
        };
        let key = format!(
            "{}:{}",
            drawing["id"].as_str().unwrap_or_default(),
            sheet["id"].as_str().unwrap_or_default()
        );
        visit(&key, &inspected, sheet)?;
    }
    match open {
        Some(id) if current.as_ref() != Some(&id) => super::mass::open(&id)?,
        None if current.is_some() => {
            host::run("drawing.close", json!({}))?;
        }
        _ => {}
    }
    Ok(())
}

/// Пункты как они есть сейчас: с листа, где заметка уже стояла, а пока листа нет — из детали.
/// Стёртая на листе заметка значит «пунктов нет».
fn current(part: &Part) -> Result<Vec<String>, PluginError> {
    let notes = part.stored_value(NOTES);
    let mut found = None;
    each_sheet(part.id, |key, _, sheet| {
        let Some(id) = notes[key].as_str() else {
            return Ok(());
        };
        if found.is_some() {
            return Ok(());
        }
        found = Some(match on_sheet(sheet, Some(id)) {
            Some(id) => {
                let note = host::run("drawing.note.inspect", json!({ "note": id }))?;
                tt::items(note["text"].as_str().unwrap_or(""))
            }
            None => Vec::new(),
        });
        Ok(())
    })?;
    Ok(found
        .unwrap_or_else(|| tt::items(part.stored_value(TEXT).as_str().unwrap_or(""))))
}

/// Записывает пункты в деталь и на первый лист каждого её чертежа.
fn write(part: &Part, items: &[String]) -> Result<Placed, PluginError> {
    let mut notes = part
        .stored_value(NOTES)
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut placed = Placed::default();
    each_sheet(part.id, |key, inspected, sheet| {
        // «Размер» или «Размеры» — по числу размеров со звёздочкой на этом чертеже.
        let mut items = items.to_vec();
        let marks = reference::count(inspected, part.id)?;
        if marks > 0 && items.iter().any(|i| *i == tt::reference(1) || *i == tt::reference(2)) {
            tt::set_reference(&mut items, marks);
        }
        let text = tt::text(&items);
        // Свой выбор шрифта не трогается, заменяется только встроенный.
        if text.is_some() && inspected["font"] == "" {
            host::run("drawing.set", json!({ "font": super::FONT }))?;
        }
        let old = notes.get(key).and_then(Value::as_str);
        match place(text.as_deref(), old, sheet, &mut placed)? {
            Some(id) => notes.insert(key.into(), id.into()),
            None => notes.remove(key),
        };
        Ok(())
    })?;

    let mut stored = part.metadata[title::STORE]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let was = stored.clone();
    let text = tt::text(items).unwrap_or_default();
    stored.insert(TEXT.into(), text.into());
    stored.insert(NOTES.into(), Value::Object(notes));
    if stored != was {
        let mut values = Map::new();
        values.insert(title::STORE.into(), Value::Object(stored));
        part.set_metadata(values)?;
    }
    Ok(placed)
}

/// Пункт о справочных размерах вслед за звёздочками на чертеже.
pub(super) fn mark(component: u64, marks: usize) -> Result<(), PluginError> {
    let part = Part::read(&Model::read()?, component)?;
    let mut items = current(&part)?;
    tt::set_reference(&mut items, marks);
    write(&part, &items)?;
    Ok(())
}

/// Размеры со звёздочкой на чертежах детали.
fn marks(part: u64) -> Result<usize, PluginError> {
    let mut marks = 0;
    each_sheet(part, |_, inspected, _| {
        marks = marks.max(reference::count(inspected, part)?);
        Ok(())
    })?;
    Ok(marks)
}

/// Вставляет выбранное в окне в требования детали.
pub fn run(params: &Value) -> Result<Value, PluginError> {
    let part = Part::read(&Model::read()?, title::chosen(params))?;
    let text = |name: &str| params[name].as_str().unwrap_or("").trim().to_string();
    let mut saved = templates()?;
    let mut items = if params["clear"] == true {
        Vec::new()
    } else {
        current(&part)?
    };
    let template = text("template");
    if params["forget"] == true {
        if saved.remove(&template).is_some() {
            save_templates(&saved)?;
        }
    } else if let Some(chosen) = saved.get(&template) {
        items = chosen.clone();
    }

    let mut unfilled = false;
    for i in 1..=2 {
        let kind = text(&format!("item{i}"));
        if let Some(phrase) = kind.strip_prefix(PHRASE) {
            tt::add(&mut items, phrase.to_string());
        } else if !kind.is_empty() {
            let marks = if kind == "reference" {
                marks(part.id)?
            } else {
                0
            };
            let variant = text(&format!("variant{i}"));
            match tt::item(&kind, &variant, &text(&format!("value{i}")), marks) {
                Some(item) => tt::add(&mut items, item),
                None => unfilled = true,
            }
        }
    }
    let own = text("own");
    for item in tt::items(&own) {
        tt::add(&mut items, item);
    }
    if params["remember"] == true && !own.is_empty() {
        let mut library = phrases::load()?;
        library.add(&own);
        phrases::save(&library)?;
    }
    let name = text("save_as");
    if !name.is_empty() && !items.is_empty() {
        saved.insert(name.clone(), items.clone());
        save_templates(&saved)?;
    }

    let placed = write(&part, &items)?;
    let mut message = if unfilled {
        "Впишите значение пункта.".to_string()
    } else if items.is_empty() {
        "Пунктов нет.".to_string()
    } else if placed.sheets == 0 {
        format!("Записано в деталь, пунктов: {}. Чертежа пока нет.", items.len())
    } else {
        format!("Пунктов в требованиях: {}.", items.len())
    };
    if placed.over_view > 0 {
        message += " Текст залезает на вид.";
    }
    host::say(&message);
    Ok(json!({ "sheets": placed.sheets, "items": items.len(), "message": message }))
}

/// Строки списка «Типовой текст»: готовые пункты, числа в них правят уже на чертеже.
fn rows() -> Result<Vec<String>, PluginError> {
    let ready = [
        ("deviations", "14", ""),
        ("deviations", "12", ""),
        ("deviations", "m", ""),
        ("form", "mK", ""),
        ("radius", "", "5"),
        ("hardness", "", "40...45 HRC"),
        ("coating", "", "Ц9.хр"),
    ];
    let mut rows: Vec<String> = ready
        .iter()
        .filter_map(|(kind, variant, value)| tt::item(kind, variant, value, 2))
        .collect();
    rows.extend(phrases::load()?.list());
    rows.insert(0, "Свой текст.".to_string());
    Ok(rows)
}

/// Открывает список внизу окна.
pub fn show_list() -> Result<Value, PluginError> {
    let updates: Vec<Datum> = rows()?
        .into_iter()
        .enumerate()
        .map(|(i, row)| Datum {
            path: format!("/phrases/{i}/name"),
            value: PanelValue::Text(row.replace('\u{a0}', " ")),
        })
        .collect();
    ui::clear_data("tt")?;
    ui::set_data("tt", &updates)?;
    ui::show_panel("tt", true)?;
    Ok(json!({}))
}

/// Щелчок по строке списка: пункт сразу встаёт в требования.
pub fn pick(path: &str, row: Option<&str>) -> Result<(), PluginError> {
    let rows = rows()?;
    let found = row
        .into_iter()
        .chain(path.split('/'))
        .find_map(|part| part.parse::<usize>().ok())
        .and_then(|i| rows.get(i).cloned());
    let Some(item) = found else {
        return Ok(());
    };
    let part = Part::read(&Model::read()?, 0)?;
    let mut items = current(&part)?;
    tt::add(&mut items, item);
    write(&part, &items)?;
    host::say(&format!("Пунктов в требованиях: {}.", items.len()));
    Ok(())
}
