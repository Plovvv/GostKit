//! Галочка «Покупные не сечь»: стандартные и прочие изделия на разрезах сборки показаны целыми.
//!
//! SolidCraft 0.71.0 не умеет исключать деталь из разреза. Поэтому такие детали скрываются в самом
//! разрезе и рисуются целыми отдельным видом, точно наложенным сверху. Прячутся только те, что
//! секущая плоскость режет вдоль (ГОСТ 2.305-2008, п. 9.6); разрезанные поперёк остаются
//! заштрихованными. Наложенный вид не заслоняет линии разреза под собой: видимая граница между
//! соседними деталями проходит через стержень крепежа. Свои детали не трогаются.

use super::mass;
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::user_storage;
use crate::host;
use gost_solidcraft::bom_import;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Начало имени наложенного вида; дальше номер разреза. По нему вид находится при повторе.
const NAME: &str = "Без сечения ";

/// Ключ галочки в настройках пользователя SolidCraft; есть значение, значит поставлена.
const KEY: &str = "uncut";

pub fn enabled() -> Result<bool, PluginError> {
    Ok(user_storage::get(KEY)?.is_some())
}

/// Щелчок по галочке: запоминает выбор и сразу переделывает разрезы всех чертежей.
pub fn toggle(params: &Value) -> Result<Value, PluginError> {
    let on = params["value"]["flag"] == true;
    if on {
        user_storage::set(KEY, "1")?;
    } else {
        user_storage::remove(KEY)?;
    }
    let done = host::quiet(|| all(on));
    let done = match done {
        Ok(done) => done,
        Err(error) => {
            host::say("Разрезы переделать не удалось. Откройте чертёж и щёлкните галочку ещё раз.");
            return Err(error);
        }
    };
    let message = message(on, &done);
    host::say(&message);
    Ok(json!({ "on": on, "parts": done.parts, "sections": done.sections, "message": message }))
}

fn message(on: bool, done: &Done) -> String {
    let mut message = match (on, done.parts) {
        (true, 0) => {
            "Стандартных и прочих изделий, разрезанных вдоль, на разрезах нет.".to_string()
        }
        (true, parts) => format!(
            "Без сечения изделий: {parts}, разрезов: {}. После правки разреза нажмите «Оформить по ГОСТ».",
            done.sections
        ),
        (false, _) => "Разрезы снова обычные.".to_string(),
    };
    if done.skipped > 0 {
        message += &format!(" Повёрнутые разрезы пропущены: {}.", done.skipped);
    }
    message
}

/// Все чертежи модели, с возвратом к открытому.
fn all(on: bool) -> Result<Done, PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings.iter().find(|d| d["open"] == true);
    let mut done = Done::default();
    for drawing in &drawings {
        mass::open(&drawing["id"])?;
        run(&drawing["id"], on, &mut done)?;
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

/// Для «Оформить по ГОСТ»: при поставленной галочке обновить разрезы.
pub fn apply_if_enabled() -> Result<(), PluginError> {
    if enabled()? {
        all(true)?;
    }
    Ok(())
}

/// Путь вхождения от корня сборки.
type Path = Vec<u64>;

/// Что сделано на листах: разрезы и детали без сечения на них.
#[derive(Default)]
struct Done {
    sections: usize,
    parts: usize,
    skipped: usize,
}

/// Открытый чертёж: наложить виды без сечения или убрать их.
fn run(drawing: &Value, on: bool, done: &mut Done) -> Result<(), PluginError> {
    let sheets = host::run("drawing.inspect", json!({}))?;
    let (standard, owners) = if on {
        (standard_components()?, owners()?)
    } else {
        Default::default()
    };
    for sheet in sheets["sheets"].as_array().into_iter().flatten() {
        let views = sheet["views"].as_array().cloned().unwrap_or_default();
        // Наложенные виды по именам: drawing.inspect имени вида не называет.
        let mut overlays: BTreeMap<String, String> = BTreeMap::new();
        for view in views.iter().filter(|v| v["kind"] == "base") {
            let Some(id) = view["id"].as_str() else {
                continue;
            };
            if let Some(name) = inspect(id)?["name"].as_str() {
                overlays.insert(name.to_string(), id.to_string());
            }
        }
        for view in views.iter().filter(|v| v["kind"] == "section") {
            let Some(id) = view["id"].as_str() else {
                continue;
            };
            let name = format!("{NAME}{id}");
            match overlays.remove(&name) {
                Some(overlay) if !on => restore(drawing, id, &overlay)?,
                overlay if on => section(
                    drawing,
                    sheet,
                    id,
                    &name,
                    overlay.as_deref(),
                    &standard,
                    &owners,
                    done,
                )?,
                _ => {}
            }
        }
        // Остались виды от удалённых разрезов.
        for (name, overlay) in overlays {
            if name.starts_with(NAME) {
                delete(drawing, &overlay)?;
            }
        }
    }
    Ok(())
}

/// Удаляет наложенный вид. Команды удаления вида нет, есть удаление выделенного.
fn delete(drawing: &Value, view: &str) -> Result<(), PluginError> {
    let item = json!({ "type": "drawing", "drawing": drawing, "object": view });
    host::run("selection.delete", json!({ "items": [item] }))?;
    Ok(())
}

/// Возвращает разрезу обычный вид.
fn restore(drawing: &Value, view: &str, overlay: &str) -> Result<(), PluginError> {
    let before = inspect(view)?;
    let ours = paths(&inspect(overlay)?["settings"]["occurrences"]["value"]);
    let hidden = paths(&before["settings"]["hide"]["value"]);
    let user: BTreeSet<Path> = hidden.difference(&ours).cloned().collect();
    edit(view, json!({ "hide": keep(&user) }))?;
    let now = inspect(view)?;
    if let (Some(start), Some(moved)) = (origin(&before), origin(&now)) {
        shift(view, &now, moved, start)?;
    }
    keep_label(view, &before)?;
    delete(drawing, overlay)
}

fn keep(paths: &BTreeSet<Path>) -> Value {
    if paths.is_empty() {
        Value::Null
    } else {
        json!(paths)
    }
}

/// Определения компонентов, которые сами не разрабатываются.
fn standard_components() -> Result<BTreeSet<u64>, PluginError> {
    let bom = host::run("assembly.bom", json!({ "levels": "all" }))?;
    Ok(bom["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| bom_import::is_bought(row))
        .flat_map(|row| row["components"].as_array().cloned().unwrap_or_default())
        .filter_map(|c| c.as_u64())
        .collect())
}

/// Какого компонента каждое вхождение.
fn owners() -> Result<BTreeMap<u64, u64>, PluginError> {
    let list = host::run("component.list", json!({}))?;
    Ok(list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| c["occurrences"].as_array().cloned().unwrap_or_default())
        .filter_map(|o| Some((o["id"].as_u64()?, o["component"].as_u64()?)))
        .collect())
}

fn paths(value: &Value) -> BTreeSet<Path> {
    let list = value.as_array().or_else(|| value["occurrences"].as_array());
    list.into_iter()
        .flatten()
        .filter_map(|p| p.as_array())
        .map(|p| p.iter().filter_map(Value::as_u64).collect())
        .collect()
}

fn inspect(view: &str) -> Result<Value, PluginError> {
    host::run("drawing.view.inspect", json!({ "view": view }))
}

fn edit(view: &str, set: Value) -> Result<(), PluginError> {
    host::run("drawing.view.edit", json!({ "view": view, "set": set }))?;
    Ok(())
}

/// Масштаб вида, «2:1» как число.
fn scale(view: &Value) -> Option<f64> {
    let text = view["settings"]["scale"]["value"].as_str()?;
    let (a, b) = text.split_once(':')?;
    Some(a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?)
}

/// Где на листе начало координат вида: по нему два вида одного направления совмещаются.
fn origin(view: &Value) -> Option<[f64; 2]> {
    let k = scale(view)?;
    let at = |i: usize| {
        Some(view["boundary_mm"]["min"][i].as_f64()? - k * view["extents"]["min"][i].as_f64()?)
    };
    Some([at(0)?, at(1)?])
}

/// Сдвигает вид, поставленный по точке, так, чтобы начало координат пришло из `from` в `to`.
fn shift(view: &str, seen: &Value, from: [f64; 2], to: [f64; 2]) -> Result<(), PluginError> {
    let by = [to[0] - from[0], to[1] - from[1]];
    let at = &seen["place"]["at"];
    if let (Some(x), Some(y)) = (at[0].as_f64(), at[1].as_f64())
        && by[0].abs() + by[1].abs() > 1e-6
    {
        edit(view, json!({ "place": { "at": [x + by[0], y + by[1]] } }))?;
    }
    Ok(())
}

/// Возвращает подпись разреза («А-А») на прежнее место: SolidCraft ставит её над габаритом, а он
/// без скрытых деталей другой, и подпись легла бы на крепёж.
fn keep_label(view: &str, before: &Value) -> Result<(), PluginError> {
    let corner = |seen: &Value, i: usize| seen["label"]["box_mm"]["min"][i].as_f64();
    let (Some(x), Some(y)) = (corner(before, 0), corner(before, 1)) else {
        return Ok(());
    };
    let now = inspect(view)?;
    if corner(&now, 0) == Some(x) && corner(&now, 1) == Some(y) {
        return Ok(());
    }
    // Нынешнее смещение SolidCraft не называет, поэтому отсчёт от обычного места.
    edit(view, json!({ "label": { "offset": [0.0, 0.0] } }))?;
    let plain = inspect(view)?;
    if let (Some(px), Some(py)) = (corner(&plain, 0), corner(&plain, 1)) {
        edit(view, json!({ "label": { "offset": [x - px, y - py] } }))?;
    }
    Ok(())
}

/// Ось детали лежит вдоль секущей плоскости: направление взгляда ей поперёк.
fn lengthwise(path: &Path, look: &Value) -> Result<bool, PluginError> {
    let Some(last) = path.last() else {
        return Ok(false);
    };
    let mut params = json!({ "occurrence": last });
    if path.len() > 1 {
        params["path"] = json!(path);
    }
    let found = host::run("occurrence.properties", params)?;
    let matrix = &found["placement"]["world"]["matrix"];
    let along: f64 = (0..3)
        .map(|i| matrix[i][2].as_f64().unwrap_or(0.0) * look[i].as_f64().unwrap_or(0.0))
        .sum();
    Ok(along.abs() < 0.5)
}

#[allow(clippy::too_many_arguments)]
fn section(
    drawing: &Value,
    sheet: &Value,
    view: &str,
    name: &str,
    overlay: Option<&str>,
    standard: &BTreeSet<u64>,
    owners: &BTreeMap<u64, u64>,
    done: &mut Done,
) -> Result<(), PluginError> {
    let bought = |path: &Path| {
        path.iter()
            .position(|o| owners.get(o).is_some_and(|c| standard.contains(c)))
            .map(|n| path[..=n].to_vec())
    };
    let before = inspect(view)?;
    if before["rotation"].as_f64().unwrap_or(0.0) != 0.0 {
        done.skipped += 1;
        return Ok(());
    }
    let start = origin(&before);
    let hidden = paths(&before["settings"]["hide"]["value"]);
    // Скрытое прошлым разом: то, что сейчас рисует наложенный вид, а без него все покупные.
    let ours = match overlay {
        Some(overlay) => paths(&inspect(overlay)?["settings"]["occurrences"]["value"]),
        None => hidden
            .iter()
            .filter(|p| bought(p).is_some())
            .cloned()
            .collect(),
    };
    let user: BTreeSet<Path> = hidden.difference(&ours).cloned().collect();
    if hidden != user {
        edit(view, json!({ "hide": keep(&user) }))?;
    }

    // Кого режет плоскость, SolidCraft отвечает только списком заштрихованных тел.
    let scene = host::run("drawing.scene", json!({ "sheet": sheet["id"] }))?;
    let hatched: BTreeSet<String> = scene["views"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["view"] == view)
        .flat_map(|v| v["hatches"].as_array().cloned().unwrap_or_default())
        .filter_map(|h| h["body"].as_str().map(str::to_string))
        .collect();
    let seen = inspect(view)?;
    let look = &seen["direction"]["direction"];
    let mut uncut: BTreeSet<Path> = BTreeSet::new();
    for body in seen["bodies"].as_array().into_iter().flatten() {
        if !body["body"].as_str().is_some_and(|b| hatched.contains(b)) {
            continue;
        }
        let path: Path = body["path"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect();
        if let Some(part) = bought(&path)
            && lengthwise(&part, look)?
        {
            uncut.insert(part);
        }
    }

    if uncut.is_empty() {
        if let Some(overlay) = overlay {
            delete(drawing, overlay)?;
        }
        if let (Some(start), Some(now)) = (start, origin(&seen)) {
            shift(view, &seen, now, start)?;
        }
        keep_label(view, &before)?;
        return Ok(());
    }
    let all: BTreeSet<Path> = user.union(&uncut).cloned().collect();
    edit(view, json!({ "hide": keep(&all) }))?;
    let mut now = inspect(view)?;
    // Без скрытых деталей габарит разреза другой: возвращаем остальное на прежнее место.
    if let (Some(start), Some(moved)) = (start, origin(&now)) {
        shift(view, &now, moved, start)?;
        now = inspect(view)?;
    }
    keep_label(view, &before)?;

    let direction = &now["direction"];
    let towards = if direction["named"].is_string() {
        direction["named"].clone()
    } else {
        json!({ "direction": direction["direction"], "up": direction["y"], "origin": direction["origin"] })
    };
    let size = now["settings"]["scale"]["value"].clone();
    let style = now["settings"]["visual_style"]["value"].clone();
    let source = json!({ "occurrences": uncut });
    let top = match overlay {
        Some(top) => {
            edit(
                top,
                json!({ "source": source, "view": towards, "scale": size, "visual_style": style }),
            )?;
            top.to_string()
        }
        None => {
            let made = host::run(
                "drawing.view.base",
                json!({ "sheet": sheet["id"], "view": towards, "scale": size,
                    "visual_style": style, "source": source }),
            )?;
            let Some(top) = made["view"].as_str().map(str::to_string) else {
                return Err(host::invalid("view", "не удалось наложить вид"));
            };
            edit(&top, json!({ "name": name }))?;
            top
        }
    };
    let placed = inspect(&top)?;
    if let (Some(under), Some(above)) = (origin(&now), origin(&placed)) {
        shift(&top, &placed, above, under)?;
    }
    done.sections += 1;
    done.parts += uncut.len();
    Ok(())
}
