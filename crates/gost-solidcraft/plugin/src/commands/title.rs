//! «Основная надпись»: одно окно для граф, которые в SolidCraft разбросаны по разным местам.
//!
//! Обозначение, наименование, разработчик и организация пишутся в свойства детали, и чертёж
//! берёт их сам. Для остальных подписей у SolidCraft нет свойств: они хранятся в свойствах
//! под ключом `ru.gostkit` и вписываются в графы листов этой детали.
//!
//! Графу можно набрать и прямо на листе: «Забрать с листа» и «Записать» в окне переносят
//! набранное в модель. Само это не происходит: SolidCraft не даёт плагину писать, пока человек
//! не нажал кнопку, а окну не даёт читать чертёж.

use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::mass;
use gost_core::title_block::{self as tb, Form};
use serde_json::{Map, Value, json};

const MATERIALS: &str = include_str!("../../../../../data/materials.toml");
/// Свои данные плагина в свойствах детали.
pub(super) const STORE: &str = "ru.gostkit";
/// Так SolidCraft называет «материал не задан».
const NO_MATERIAL: &str = "Default";
/// Поле окна и свойство SolidCraft.
const PROPERTIES: [(&str, &str); 4] = [
    ("designation", "part_number"),
    ("name", "description"),
    ("developer", "author"),
    ("organization", "organization"),
];
/// Поле окна и графа листа.
const CELLS: [(&str, &str); 5] = [
    ("checker", "checker"),
    ("technical_control", "technical_control"),
    ("norm_control", "norm_control"),
    ("approver", "approver"),
    ("litera", "litera_1"),
];
/// Графы листа, которые берутся из модели: набранное поверх них переносится в модель.
const BOUND: [&str; 4] = ["designation", "name", "developer", "organization"];
/// Эти графы заполняются надписями поверх листа: клетка SolidCraft в строке 5 мм
/// набирает фамилию мельче, чем «Разраб.».
const SIGNATURES: [&str; 4] = ["checker", "technical_control", "norm_control", "approver"];
/// Высота фамилии, как в графе «Разраб.», мм.
const SIGNATURE_CAP: f64 = 3.5;
/// Поле листа справа и снизу от основной надписи, как в шаблонах рамки, мм.
const FRAME: f64 = 5.0;

/// Марки из таблицы GostKit: обозначение и плотность, г/см³.
fn materials() -> Vec<(&'static str, f64)> {
    let mut list = Vec::new();
    let mut name = None;
    for line in MATERIALS.lines() {
        if let Some(rest) = line.strip_prefix("designation = ") {
            name = Some(rest.trim().trim_matches('"'));
        } else if let Some(rest) = line.strip_prefix("density_kg_m3 = ")
            && let (Some(name), Ok(density)) = (name.take(), rest.trim().parse::<f64>())
        {
            list.push((name, density / 1000.0));
        }
    }
    list
}

pub(super) struct Part {
    pub(super) id: u64,
    pub(super) metadata: Value,
    /// Имена собственных тел.
    bodies: Vec<String>,
    /// Материал на чертеже: вписанный в свойства или общий для тел. `None`, если не задан.
    material: Option<String>,
}

/// Измеренные тела всей модели и список деталей. Обе команды только читают, поэтому годятся
/// и для заполнения окна.
pub(super) struct Model {
    components: Vec<Value>,
    bodies: Vec<Value>,
}

impl Model {
    pub(super) fn read() -> Result<Self, PluginError> {
        let components = host::run("component.list", json!({}))?;
        let measured = host::run("inspect.measure", json!({}))?;
        Ok(Self {
            components: components["components"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            bodies: measured["bodies"].as_array().cloned().unwrap_or_default(),
        })
    }

    /// Варианты поля «Деталь».
    pub(super) fn parts(&self) -> Vec<Value> {
        self.components
            .iter()
            .filter_map(|component| {
                let id = component["id"].as_u64()?;
                let title = if id == 0 {
                    "Вся модель".to_string()
                } else {
                    format!("Деталь «{}»", component["name"].as_str().unwrap_or(""))
                };
                Some(json!({ "const": id.to_string(), "title": title }))
            })
            .collect()
    }

    fn component(&self, id: u64) -> Option<&Value> {
        self.components.iter().find(|c| c["id"] == id)
    }

    /// Собственные тела детали.
    fn own(&self, id: u64) -> Vec<&Value> {
        let names = self.component(id).and_then(|c| c["bodies"].as_array());
        names
            .into_iter()
            .flatten()
            .filter_map(|name| self.bodies.iter().find(|b| b["name"] == *name))
            .collect()
    }

    /// Тела детали вместе с вложенными, по разу на каждое вхождение.
    fn all(&self, id: u64, depth: u8) -> Vec<&Value> {
        let mut bodies = self.own(id);
        let children = self.component(id).and_then(|c| c["children"].as_array());
        for child in children.into_iter().flatten() {
            if let Some(child) = child["component"].as_u64()
                && depth < 32
            {
                bodies.extend(self.all(child, depth + 1));
            }
        }
        bodies
    }

    /// Масса вместе с вложенными деталями, для показа в окне.
    fn mass(&self, id: u64) -> String {
        let bodies = self.all(id, 0);
        if bodies.iter().any(|b| b["material"] == NO_MATERIAL) {
            return "нужен материал".to_string();
        }
        let grams: f64 = bodies.iter().filter_map(|b| b["mass_g"].as_f64()).sum();
        // Тем же видом, что в графе листа: килограммы с запятой.
        match mass::for_title_block("0.00 kg", Some(grams)) {
            Some(kg) => format!("{kg} кг"),
            None => "нет тел".to_string(),
        }
    }
}

impl Part {
    pub(super) fn read(model: &Model, id: u64) -> Result<Self, PluginError> {
        let metadata = host::run("component.metadata", json!({ "component": id }))?;
        let mut bodies = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for body in model.own(id) {
            if let Some(name) = body["name"].as_str() {
                bodies.push(name.to_string());
            }
            match body["material"].as_str() {
                Some(m) if m != NO_MATERIAL && !names.iter().any(|n| n == m) => {
                    names.push(m.to_string())
                }
                _ => {}
            }
        }
        let typed = metadata["material"].as_str().filter(|m| !m.is_empty());
        let material = typed
            .map(str::to_string)
            .or_else(|| (!names.is_empty()).then(|| names.join(", ")));
        Ok(Self {
            id,
            metadata: metadata["metadata"].clone(),
            bodies,
            material,
        })
    }

    fn text(&self, key: &str) -> &str {
        self.metadata[key].as_str().unwrap_or("")
    }

    fn stored(&self, field: &str) -> &str {
        self.metadata[STORE][field].as_str().unwrap_or("")
    }

    /// Значение под `ru.gostkit` целиком.
    pub(super) fn stored_value(&self, field: &str) -> Value {
        self.metadata[STORE][field].clone()
    }

    pub(super) fn set_metadata(&self, values: Map<String, Value>) -> Result<(), PluginError> {
        if self.id == 0 {
            host::run("document.metadata.set", json!({ "values": values }))?;
        } else {
            host::run(
                "component.metadata.set",
                json!({ "component": self.id, "values": values }),
            )?;
        }
        Ok(())
    }
}

pub(super) fn chosen(values: &Value) -> u64 {
    values["component"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .unwrap_or(0)
}

/// Значение, которое сейчас записано в модели.
fn current<'a>(part: &'a Part, field: &str) -> &'a str {
    match PROPERTIES.iter().find(|(name, _)| *name == field) {
        Some((_, key)) => part.text(key),
        None => part.stored(field),
    }
}

/// Форма основной надписи листа по его графам: у чертежа есть «Масса», у первого листа
/// текстового документа «Наименование», у следующих только «Обозначение».
pub(super) fn form_of(sheet: &Value) -> Option<Form> {
    let cells = sheet["title_block_cells"].as_array();
    let has = |name: &str| cells.into_iter().flatten().any(|c| c["name"] == name);
    if has("mass") {
        Some(Form::First)
    } else if has("name") {
        Some(Form::Text)
    } else {
        has("designation").then_some(Form::Next)
    }
}

/// Места надписей с фамилиями на листе: графа и точка. Пусто, если на листе нет граф подписей.
fn places(sheet: &Value) -> Vec<(&'static str, [f64; 2])> {
    // На листах 2а подписей нет.
    let Some(form @ (Form::First | Form::Text)) = form_of(sheet) else {
        return Vec::new();
    };
    let Some(width) = sheet["size_mm"][0].as_f64() else {
        return Vec::new();
    };
    form.block()
        .graphs
        .into_iter()
        .filter_map(|graph| {
            let field = SIGNATURES.iter().find(|s| **s == graph.id)?;
            let [x0, y0, _, y1] = graph.rect;
            let x = width - FRAME - tb::WIDTH + x0 + tb::INDENT;
            Some((*field, [x, FRAME + (y0 + y1) / 2.0]))
        })
        .collect()
}

/// Все надписи листа.
fn notes(sheet: &Value) -> Result<Vec<Value>, PluginError> {
    sheet["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|id| host::run("drawing.note.inspect", json!({ "note": id })))
        .collect()
}

fn near(note: &Value, at: [f64; 2]) -> bool {
    (0..2).all(|i| {
        note["record"]["at"][i]
            .as_f64()
            .is_some_and(|v| (v - at[i]).abs() < 0.01)
    })
}

/// Добавляет то, что человек набрал на этом листе сам: поверх графы или в надписи с фамилией.
/// Первое найденное значение поля остаётся.
fn typed(part: &Part, sheet: &Value, found: &mut Map<String, Value>) -> Result<(), PluginError> {
    let bound = BOUND.iter().map(|name| (*name, *name));
    for (field, cell) in bound.chain(CELLS).chain([("material", "material")]) {
        let Some(text) = sheet["title_block_overrides"][cell]
            .as_str()
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        // Литеру в клетку ставит само окно: новое только то, что отличается от записанного.
        if field != "material" && text == current(part, field) {
            continue;
        }
        found.entry(field).or_insert_with(|| text.into());
    }
    let notes = notes(sheet)?;
    for (field, at) in places(sheet) {
        for note in notes.iter().filter(|n| near(n, at)) {
            if let Some(text) = note["text"].as_str()
                && !text.is_empty()
                && text != part.stored(field)
            {
                found.entry(field).or_insert_with(|| text.into());
            }
        }
    }
    Ok(())
}

/// Заполняет окно тем, что уже есть в модели.
pub fn fields(values: &Value) -> Result<Value, PluginError> {
    let model = Model::read()?;
    let part = Part::read(&model, chosen(values))?;

    let keep = match &part.material {
        Some(material) => format!("Оставить: {material}"),
        None => "Не задан".to_string(),
    };
    let mut choices = vec![json!({ "const": "", "title": keep })];
    choices.extend(
        materials()
            .into_iter()
            .map(|(name, _)| json!({ "const": name, "title": name })),
    );

    let mut reply = Map::new();
    reply.insert("component".into(), json!({ "choices": model.parts() }));
    reply.insert(
        "material".into(),
        json!({ "choices": choices, "default": "" }),
    );
    reply.insert(
        "mass".into(),
        json!({ "value": model.mass(part.id), "enabled": false }),
    );
    for (field, _) in PROPERTIES.into_iter().chain(CELLS) {
        reply.insert(field.into(), json!({ "default": current(&part, field) }));
    }
    Ok(Value::Object(reply))
}

/// Назначает марку телам детали, при нужде создавая материал в модели.
fn assign(part: &Part, name: &str) -> Result<(), PluginError> {
    let listed = host::run("material.list", json!({}))?;
    let exists = listed["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|m| m["name"] == name);
    if !exists {
        let Some((_, density)) = materials().into_iter().find(|(n, _)| *n == name) else {
            return Err(host::invalid("material", "нет такой марки"));
        };
        host::run(
            "material.create",
            json!({ "name": name, "density_g_cm3": density }),
        )?;
    }
    host::run(
        "material.assign",
        json!({ "bodies": part.bodies, "material": name }),
    )?;
    Ok(())
}

/// Что изменить в графах одного листа. Свой текст человека в пустых полях окна не трогается.
fn overrides(part: &Part, params: &Value, material: bool, sheet: &Value) -> Map<String, Value> {
    let cells = sheet["title_block_cells"].as_array();
    let has = |name: &str| cells.into_iter().flatten().any(|c| c["name"] == name);
    let mut changes = Map::new();
    for (field, cell) in CELLS {
        let Some(text) = params[field].as_str().filter(|_| has(cell)) else {
            continue;
        };
        if SIGNATURES.contains(&field) {
            // Клетка остаётся пустой: фамилия стоит надписью. Свой текст человека не трогаем.
            let ours = !text.is_empty() || !part.stored(field).is_empty();
            if ours && !sheet["title_block_overrides"][cell].is_null() {
                changes.insert(cell.into(), Value::Null);
            }
        } else if !text.is_empty() {
            changes.insert(cell.into(), text.into());
        } else if !part.stored(field).is_empty() {
            changes.insert(cell.into(), Value::Null);
        }
    }
    // Набранное поверх этих граф уже в модели: клетка снова показывает её значение.
    for cell in BOUND {
        if has(cell) && !sheet["title_block_overrides"][cell].is_null() {
            changes.insert(cell.into(), Value::Null);
        }
    }
    // Без материала SolidCraft печатает в графе «Default» и считает массу по условной
    // плотности: обе графы должны быть пустыми.
    for cell in ["material", "mass"] {
        if !has(cell) {
            continue;
        }
        if !material {
            changes.insert(cell.into(), "".into());
        } else if cell == "material" && !sheet["title_block_overrides"][cell].is_null()
            || sheet["title_block_overrides"][cell] == ""
        {
            changes.insert(cell.into(), Value::Null);
        }
    }
    changes
}

/// Ставит фамилии надписями на свои места. Прежняя надпись на том же месте заменяется,
/// после очистки поля удаляется.
fn signatures(part: &Part, params: &Value, filled: bool, sheet: &Value) -> Result<(), PluginError> {
    let places = places(sheet);
    if places.is_empty() {
        return Ok(());
    }
    let notes = notes(sheet)?;
    for (field, at) in places {
        let Some(text) = params[field].as_str() else {
            continue;
        };
        if text.is_empty() && (!filled || part.stored(field).is_empty()) {
            continue;
        }
        let mut kept = false;
        for note in notes.iter().filter(|n| near(n, at)) {
            if !kept && note["text"] == text {
                kept = true;
            } else {
                host::run("drawing.note.delete", json!({ "note": note["note"] }))?;
            }
        }
        if !kept && !text.is_empty() {
            host::run(
                "drawing.note.add",
                json!({
                    "anchor": { "sheet": sheet["id"] },
                    "at": at,
                    "content": [{ "text": text }],
                    "cap_mm": SIGNATURE_CAP,
                    "align": "left",
                }),
            )?;
        }
    }
    Ok(())
}

/// Показывает ли лист эту деталь этой же модели.
pub(super) fn documents(inspected: &Value, sheet: &Value, part: u64) -> bool {
    let documents = &sheet["documents"];
    let external = inspected["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| s["id"] == documents["source"] && s["path"].is_string());
    !external && documents["component"].as_u64() == Some(part)
}

/// Обходит листы этой детали во всех чертежах и возвращает открытый чертёж на место.
/// Возвращает число листов.
fn each_sheet(
    part: &Part,
    mut visit: impl FnMut(&Value) -> Result<(), PluginError>,
) -> Result<u32, PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| &d["id"]);
    let mut current = before;
    let mut count = 0;
    for drawing in &drawings {
        if current != Some(&drawing["id"]) {
            super::mass::open(&drawing["id"])?;
            current = Some(&drawing["id"]);
        }
        let inspected = host::run("drawing.inspect", json!({}))?;
        for sheet in inspected["sheets"].as_array().into_iter().flatten() {
            if !documents(&inspected, sheet, part.id) {
                continue;
            }
            count += 1;
            visit(sheet)?;
        }
    }
    match before {
        Some(id) if current != before => super::mass::open(id)?,
        None if current.is_some() => {
            host::run("drawing.close", json!({}))?;
        }
        _ => {}
    }
    Ok(count)
}

/// Что сделано записью: сколько листов, оговорка и какие поля взяты с листов.
struct Written {
    sheets: u32,
    note: &'static str,
    taken: Vec<String>,
}

/// Записывает окно в модель и в листы.
pub fn run(params: &Value) -> Result<Value, PluginError> {
    let Written { sheets, note, .. } = write(params)?;
    let message = if sheets == 0 {
        format!(
            "Свойства записаны. Листов этой детали пока нет: после создания чертежа откройте окно и нажмите «Записать» ещё раз.{note}"
        )
    } else {
        format!("Записано. Листов обновлено: {sheets}.{note}")
    };
    host::say(&message);
    Ok(json!({ "sheets": sheets, "message": message }))
}

/// Название графы для сообщения.
fn label(field: &str) -> &str {
    match field {
        "designation" => "Обозначение",
        "name" => "Наименование",
        "material" => "Материал",
        "organization" => "Организация",
        "developer" => "Разраб.",
        "checker" => "Пров.",
        "technical_control" => "Т. контр.",
        "norm_control" => "Н. контр.",
        "approver" => "Утв.",
        "litera" => "Литера",
        other => other,
    }
}

/// «Забрать с листа»: переносит набранное на листах открытого чертежа в модель без окна.
pub fn accept() -> Result<Value, PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    let mut parts = Vec::new();
    for sheet in inspected["sheets"].as_array().into_iter().flatten() {
        if let Some(id) = sheet["documents"]["component"].as_u64()
            && documents(&inspected, sheet, id)
            && !parts.contains(&id)
        {
            parts.push(id);
        }
    }
    let mut taken: Vec<String> = Vec::new();
    for id in parts {
        for field in write(&json!({ "component": id.to_string() }))?.taken {
            let name = label(&field).to_string();
            if !taken.contains(&name) {
                taken.push(name);
            }
        }
    }
    let message = if taken.is_empty() {
        "Набранного поверх граф на листе нет, переносить нечего.".to_string()
    } else {
        format!(
            "Перенесено в модель: {}.",
            taken.join(", ").trim_end_matches('.')
        )
    };
    host::say(&message);
    Ok(json!({ "taken": taken, "message": message }))
}

fn write(params: &Value) -> Result<Written, PluginError> {
    let part = Part::read(&Model::read()?, chosen(params))?;
    // Масса приходит только из заполненного окна: без неё пустое поле ничего не стирает.
    let filled = params["mass"].as_str().is_some_and(|m| !m.is_empty());

    // Набранное на листах новее записанного в модели. Оно уступает только тому, что человек
    // поменял в самом окне.
    let mut found = Map::new();
    each_sheet(&part, |sheet| typed(&part, sheet, &mut found))?;
    let mut params = params.as_object().cloned().unwrap_or_default();
    let written = found.remove("material");
    let mut taken = Vec::new();
    for (field, text) in found {
        let untouched = params
            .get(&field)
            .and_then(Value::as_str)
            .is_none_or(|p| p == current(&part, &field));
        if untouched {
            taken.push(field.clone());
            params.insert(field, text);
        }
    }
    let mut params = Value::Object(params);

    let mut values = Map::new();
    for (field, key) in PROPERTIES {
        if let Some(text) = params[field].as_str()
            && text != part.text(key)
            && (filled || !text.is_empty())
        {
            values.insert(key.into(), text.into());
        }
    }
    let mut stored = part.metadata[STORE]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let before = stored.clone();
    for (field, _) in CELLS {
        if let Some(text) = params[field].as_str() {
            if !text.is_empty() {
                stored.insert(field.into(), text.into());
            } else if filled {
                stored.remove(field);
            }
        }
    }
    if stored != before {
        values.insert(STORE.into(), Value::Object(stored));
    }

    let mut note = "";
    let mut material = part.material.is_some();
    // Материал, набранный на листе: марка из таблицы назначается телам, иной текст пишется
    // в свойства как есть.
    if params["material"].as_str().is_none_or(str::is_empty)
        && let Some(text) = written.as_ref().and_then(Value::as_str)
    {
        taken.push("material".to_string());
        if materials().iter().any(|(name, _)| *name == text) {
            params["material"] = text.into();
        } else {
            values.insert("material".into(), text.into());
            material = true;
        }
    }
    match params["material"].as_str().filter(|m| !m.is_empty()) {
        Some(_) if part.bodies.is_empty() => note = " Своих тел нет, материал не назначен.",
        Some(name) => {
            assign(&part, name)?;
            // Вписанный руками материал перекрыл бы назначенный.
            if !part.text("material").is_empty() {
                values.insert("material".into(), "".into());
            }
            material = true;
        }
        None => {}
    }
    if !values.is_empty() {
        part.set_metadata(values)?;
    }

    let count = each_sheet(&part, |sheet| {
        signatures(&part, &params, filled, sheet)?;
        let changes = overrides(&part, &params, material, sheet);
        if !changes.is_empty() {
            host::run(
                "drawing.sheet.set",
                json!({ "sheet": sheet["id"], "title_block_overrides": changes }),
            )?;
        }
        Ok(())
    })?;
    if count > 0 {
        // Вторую кнопку нажимать не нужно: графа «Масса» обновляется сразу.
        super::mass::run(true)?;
    }
    Ok(Written {
        sheets: count,
        note,
        taken,
    })
}
