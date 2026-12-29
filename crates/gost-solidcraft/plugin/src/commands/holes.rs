//! «Подписать отверстие» и «Обновить подписи».
//!
//! Подпись это заметка SolidCraft с выноской на кромку отверстия (стрелка ходит за моделью) и
//! значок с одной тонкой линией: он продолжает площадку выноски и делает из неё полку. Значок
//! называется по номеру заметки, по этому имени подпись потом находят и обновляют.

use super::FONT;
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::hole_label::{Hole, Thread};
use serde_json::{Value, json};

use super::busy::{Busy, around, shift, xy};
use super::roughness::ratio;

const SHELF: &str = "gostkit-shelf ";
const CAP: f64 = 5.0;
/// Смещение полки вбок на миллиметр высоты: выноска идёт под 60 градусов.
const SLANT: f64 = 0.58;
const NO_FONT: &str =
    "Текст стоит без полки: установите шрифт GostKit и нажмите «Обновить подписи».";

type Point = [f64; 3];

fn point(value: &Value) -> Option<Point> {
    Some([value[0].as_f64()?, value[1].as_f64()?, value[2].as_f64()?])
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Расстояние от точки до оси.
fn off_axis(p: Point, origin: Point, axis: Point) -> f64 {
    let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
    let along = dot(d, axis);
    (dot(d, d) - along * along).max(0.0).sqrt()
}

fn shape(hole: &Value) -> Option<Hole> {
    let pair =
        |value: &Value, second: &str| Some((value["diameter"].as_f64()?, value[second].as_f64()?));
    Some(Hole {
        diameter: hole["diameter"].as_f64()?,
        blind_depth: hole["depth"].as_f64().filter(|_| hole["through"] == false),
        thread: hole["thread"]["designation"].as_str().map(|name| Thread {
            designation: name.into(),
            left: hole["thread"]["hand"] == "left",
        }),
        counterbore: pair(&hole["counterbore"], "depth"),
        countersink: pair(&hole["countersink"], "angle_deg"),
    })
}

/// Отверстия модели, как они есть сейчас.
pub(super) fn model_holes() -> Result<Vec<Value>, PluginError> {
    let reply = host::run("inspect.holes", json!({}))?;
    Ok(reply["holes"].as_array().cloned().unwrap_or_default())
}

/// Текст подписи: над полкой и под ней. Одинаковые считаются по всей детали.
fn text(holes: &[Value], hole: &Value) -> Option<String> {
    let this = shape(hole)?;
    let count = holes
        .iter()
        // У резьбовых глубина сверления в запись не входит, но разные глубины это разные отверстия.
        .filter(|other| other["body"] == hole["body"] && shape(other).as_ref() == Some(&this))
        .count();
    // Пустой второй строке нужен неразрывный пробел: площадка выноски идёт по середине текста.
    let below = Hole::below(count).unwrap_or_else(|| "\u{a0}".into());
    Some(format!("{}\n{below}", this.above()))
}

/// Выбранная в модели стенка или кромка: точка на оси и сама ось.
pub(super) fn selected() -> Result<Option<(Point, Point, Value)>, PluginError> {
    let selection = host::run("selection.get", json!({}))?;
    Ok(selection["items"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|item| {
            let (on, axis) = match point(&item["surface"]["origin"]) {
                Some(origin) => (origin, point(&item["surface"]["axis"])?),
                None => (point(&item["center"])?, point(&item["axis"])?),
            };
            Some((on, axis, item["body"].clone()))
        }))
}

/// Вид, смотрящий вдоль оси отверстия.
struct View {
    drawing: Value,
    id: Value,
    /// Размер вида на листе, мм.
    size: [f64; 2],
    /// Заметки, которые на виде уже есть.
    notes: Vec<Value>,
    /// Ширина листа, мм.
    sheet: f64,
    /// Радиус устья отверстия на листе, мм.
    scale: f64,
    /// Размеры вида: подпись на них не садится.
    dimensions: Value,
    /// Оси вида в осях модели.
    x: Point,
    y: Point,
}

/// Ищет вид вдоль оси, лучше со стороны входа. Оставляет открытым чертёж найденного вида.
fn view_along(drawings: &[Value], axis: Point) -> Result<Option<View>, PluginError> {
    let mut behind = None;
    for drawing in drawings {
        super::mass::open(&drawing["id"])?;
        let inspected = host::run("drawing.inspect", json!({}))?;
        for sheet in inspected["sheets"].as_array().into_iter().flatten() {
            for view in sheet["views"].as_array().into_iter().flatten() {
                if view["kind"] == "section" {
                    continue;
                }
                let info = host::run("drawing.view.inspect", json!({ "view": view["id"] }))?;
                let direction = &info["direction"];
                let (Some(along), Some(x), Some(y)) = (
                    point(&direction["direction"]),
                    point(&direction["x"]),
                    point(&direction["y"]),
                ) else {
                    continue;
                };
                let towards = dot(along, axis);
                if towards.abs() < 0.999 {
                    continue;
                }
                let bounds = &info["boundary_mm"];
                let side = |i: usize| Some(bounds["max"][i].as_f64()? - bounds["min"][i].as_f64()?);
                let (Some(width), Some(height)) = (side(0), side(1)) else {
                    continue;
                };
                let found = View {
                    drawing: drawing["id"].clone(),
                    id: view["id"].clone(),
                    size: [width, height],
                    sheet: sheet["size_mm"][0].as_f64().unwrap_or(f64::MAX),
                    scale: info["settings"]["scale"]["value"]
                        .as_str()
                        .and_then(ratio)
                        .unwrap_or(1.0),
                    notes: view["notes"].as_array().cloned().unwrap_or_default(),
                    dimensions: view["dimensions"].clone(),
                    x,
                    y,
                };
                if towards > 0.0 {
                    return Ok(Some(found));
                }
                behind.get_or_insert(found);
            }
        }
    }
    if let Some(view) = &behind {
        super::mass::open(&view.drawing)?;
    }
    Ok(behind)
}

/// Левый и правый край текста заметки на листе, мм.
fn text_sides(layout: &Value) -> Option<(f64, f64)> {
    let corners = layout["text_box"].as_array()?;
    let x = corners.iter().filter_map(|corner| corner[0].as_f64());
    let left = x.clone().fold(f64::INFINITY, f64::min);
    let right = x.fold(f64::NEG_INFINITY, f64::max);
    (left <= right).then_some((left, right))
}

/// Переносит только что поставленную заметку вверх и чуть правее её отверстия, чтобы выноска
/// вышла короткой. Если там уже есть подпись, ставит выше неё.
fn settle(note: &str, view: &View, mouth: f64) -> Result<(), PluginError> {
    let info = host::run("drawing.note.inspect", json!({ "note": note }))?;
    let place = host::run("drawing.view.inspect", json!({ "view": view.id }))?;
    let bounds = &place["boundary_mm"];
    let (Some(tip), Some(min), Some(max)) = (
        xy(&info["layout"]["arrows"][0]["tip"]),
        xy(&bounds["min"]),
        xy(&bounds["max"]),
    ) else {
        return Ok(());
    };
    let Some((from, to)) = text_sides(&info["layout"]) else {
        return Ok(());
    };
    let width = to - from;
    // Стрелка сначала ставится вправо вверх, отсюда и центр отверстия.
    let r = mouth / 2.0 * view.scale / std::f64::consts::SQRT_2;
    let centre = [tip[0] - r, tip[1] - r];
    let side = if centre[0] < (min[0] + max[0]) / 2.0 {
        -1.0
    } else {
        1.0
    };
    let place_at = |taken: u32| {
        let up = max[1] + 8.0 + 16.0 * f64::from(taken);
        let near = centre[0] + side * ((up - centre[1]) * SLANT + 2.0);
        let left = if side > 0.0 { near } else { near - width };
        // Не дальше рамки листа: слева поле 20 мм, справа 5 (ГОСТ 2.104).
        left.min(view.sheet - 7.0 - width).max(22.0)
    };
    let left = place_at(0);
    let mut taken = 0;
    for other in &view.notes {
        let other = host::run("drawing.note.inspect", json!({ "note": other }))?;
        // Запас на площадку и промежуток между подписями.
        if text_sides(&other["layout"])
            .is_some_and(|(a, b)| a - 8.0 < left + width && b + 8.0 > left)
        {
            taken += 1;
        }
    }
    let at = [
        place_at(taken) - (min[0] + max[0]) / 2.0,
        view.size[1] / 2.0 + 8.0 + 16.0 * f64::from(taken),
    ];
    move_note(note, at)?;
    let mut busy = Busy::default();
    busy.annotations(&view.dimensions, "drawing.dimension.inspect", "dimension")?;
    let info = host::run("drawing.note.inspect", json!({ "note": note }))?;
    if let Some([dx, dy]) = clearance(&busy, &info["layout"])
        && (dx, dy) != (0.0, 0.0)
    {
        move_note(note, [at[0] + dx, at[1] + dy])?;
    }
    Ok(())
}

fn move_note(note: &str, at: [f64; 2]) -> Result<(), PluginError> {
    host::run(
        "drawing.note.edit",
        json!({ "note": note, "set": { "at": at } }),
    )?;
    Ok(())
}

/// Ставит стрелку подписи так, чтобы выноска шла по радиусу, то есть смотрела в центр окружности.
/// ГОСТ 2.316-2008 направления не требует, так чертёж читается однозначно. Остриё выноски
/// SolidCraft не переносится, поэтому заметка ставится заново. Возвращает номер заметки.
fn radial(note: &str, view: &Value, hole: &Value) -> Result<String, PluginError> {
    let info = host::run("drawing.note.inspect", json!({ "note": note }))?;
    let place = host::run("drawing.view.inspect", json!({ "view": view }))?;
    let direction = &place["direction"];
    let record = &info["record"];
    let plain = record["branches"].as_array().is_none_or(Vec::is_empty);
    let (Some(x), Some(y), Some(tip), Some(center), Some(this)) = (
        point(&direction["x"]),
        point(&direction["y"]),
        point(&info["point"]),
        point(&hole["center"]),
        shape(hole),
    ) else {
        return Ok(note.to_string());
    };
    let (Some(head), Some(knee), Some(scale)) = (
        xy(&info["layout"]["arrows"][0]["tip"]),
        xy(&info["layout"]["leaders"][0][1]),
        place["settings"]["scale"]["value"].as_str().and_then(ratio),
    ) else {
        return Ok(note.to_string());
    };
    let turned = place["rotation"].as_f64().unwrap_or(0.0).abs() > 1e-6;
    let d = [tip[0] - center[0], tip[1] - center[1], tip[2] - center[2]];
    let r = this.mouth() / 2.0;
    let Some(to) = aim([dot(d, x), dot(d, y)], head, knee, r * scale) else {
        return Ok(note.to_string());
    };
    if turned || !plain {
        return Ok(note.to_string());
    }
    let from = [dot(d, x), dot(d, y)];
    let rim: Vec<f64> = (0..3)
        .map(|i| tip[i] + (r * to[0] - from[0]) * x[i] + (r * to[1] - from[1]) * y[i])
        .collect();
    let text = record["content"][0]["text"].clone();
    let added = host::run(
        "drawing.note.add",
        json!({
            "anchor": { "edge": { "view": view, "edge": rim } },
            "at": record["at"],
            "content": [{ "text": text }],
            "cap_mm": record["cap_mm"].as_f64().unwrap_or(CAP),
            "at_edge": "picked",
        }),
    )?;
    host::run("drawing.note.delete", json!({ "note": note }))?;
    Ok(added["note"].as_str().unwrap_or_default().to_string())
}

/// Куда от центра должна смотреть стрелка, чтобы выноска шла к излому полки по радиусу. `from`
/// стрелка от центра в модели, `head` она же на листе, `rim` радиус на листе. `None`, если
/// поправлять нечего.
fn aim(from: [f64; 2], head: [f64; 2], knee: [f64; 2], rim: f64) -> Option<[f64; 2]> {
    let unit = |v: [f64; 2]| {
        let n = v[0].hypot(v[1]);
        (n > 1e-9).then(|| [v[0] / n, v[1] / n])
    };
    let now = unit(from)?;
    let centre = [head[0] - rim * now[0], head[1] - rim * now[1]];
    let to = unit([knee[0] - centre[0], knee[1] - centre[1]])?;
    // Расхождение меньше градуса не видно.
    (now[0] * to[0] + now[1] * to[1] < 0.99985).then_some(to)
}

/// Наименьший сдвиг вправо и вверх, при котором подпись с полкой не садится на размеры, а её
/// выноска не идёт через размерное число (ГОСТ 2.307, п. 5.31).
fn clearance(busy: &Busy, layout: &Value) -> Option<[f64; 2]> {
    let [x0, y0, x1, y1] = around(&layout["text_box"])?;
    let tip = xy(&layout["arrows"][0]["tip"])?;
    let knee = xy(&layout["leaders"][0][1])?;
    let mut shifts: Vec<[f64; 2]> = (0..6)
        .flat_map(|x| (0..16).map(move |y| [6.0 * f64::from(x), 3.0 * f64::from(y)]))
        .collect();
    shifts.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
    shifts.into_iter().find(|by| {
        // Слева от текста ещё площадка выноски.
        let used = shift([x0 - 6.0, y0, x1, y1], *by);
        busy.free(used, [tip, [knee[0] + by[0], knee[1] + by[1]]])
    })
}

/// Ставит или переставляет полку под заметкой. `false`, если SolidCraft не разложил текст
/// заметки: так бывает, когда чертёжный шрифт не установлен.
fn shelf(note: &str, view: &Value) -> Result<bool, PluginError> {
    let info = host::run("drawing.note.inspect", json!({ "note": note }))?;
    let layout = &info["layout"];
    let place = host::run("drawing.view.inspect", json!({ "view": view }))?;
    let bounds = &place["boundary_mm"];
    let middle = |i: usize| Some((bounds["max"][i].as_f64()? + bounds["min"][i].as_f64()?) / 2.0);
    let end = layout["leaders"][0]
        .as_array()
        .and_then(|points| points.last());
    let (Some(end_x), Some(end_y), Some(cx), Some(cy)) = (
        end.and_then(|p| p[0].as_f64()),
        end.and_then(|p| p[1].as_f64()),
        middle(0),
        middle(1),
    ) else {
        return Ok(false);
    };
    let Some((left, right)) = text_sides(layout) else {
        return Ok(false);
    };
    let (from, to) = if end_x <= left {
        (end_x, right + 1.0)
    } else if end_x >= right {
        (left - 1.0, end_x)
    } else {
        (left, right)
    };
    let symbol = host::run(
        "drawing.symbol.define",
        json!({
            "name": format!("{SHELF}{note}"),
            "pieces": [{ "stroke": {
                "path": [{ "type": "line", "a": [0.0, 0.0], "b": [to - from, 0.0] }],
                "line": "thin",
            }}],
        }),
    )?;
    host::run(
        "drawing.symbol.place",
        json!({
            "symbol": symbol["symbol"],
            "anchor": { "view": view },
            "at": [from - cx, end_y - cy],
        }),
    )?;
    Ok(true)
}

pub fn add() -> Result<Value, PluginError> {
    let Some((on, axis, body)) = selected()? else {
        return Ok(say(
            "Выберите в модели стенку или кромку отверстия и нажмите кнопку ещё раз.",
        ));
    };
    let holes = model_holes()?;
    let distance = |hole: &Value| {
        let center = point(&hole["center"])?;
        let along = point(&hole["axis"])?;
        let coaxial = dot(along, axis).abs() > 0.999
            && off_axis(on, center, along) < 0.01
            && (body.is_null() || hole["body"] == body);
        let d = [on[0] - center[0], on[1] - center[1], on[2] - center[2]];
        coaxial.then(|| dot(d, d))
    };
    let target = holes
        .iter()
        .filter_map(|hole| Some((distance(hole)?, hole)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, hole)) = target else {
        return Ok(say(
            "Это не отверстие: выберите стенку или кромку отверстия.",
        ));
    };
    let (Some(content), Some(center), Some(along), Some(this)) = (
        text(&holes, hole),
        point(&hole["center"]),
        point(&hole["axis"]),
        shape(hole),
    ) else {
        return Ok(say(
            "Об этом отверстии не хватает данных, подпись не поставлена.",
        ));
    };

    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| d["id"].clone());
    let reply = match view_along(&drawings, along)? {
        None => {
            say("Нет вида, на котором это отверстие видно с торца. Добавьте такой вид на чертёж.")
        }
        Some(view) => {
            // Свой выбор шрифта не трогается, заменяется только встроенный.
            if host::run("drawing.inspect", json!({}))?["font"] == "" {
                host::run("drawing.set", json!({ "font": FONT }))?;
            }
            // Стрелка на кромке со стороны полки: вправо вверх.
            let r = this.mouth() / 2.0 / std::f64::consts::SQRT_2;
            let rim: Vec<f64> = (0..3)
                .map(|i| center[i] + r * (view.x[i] + view.y[i]))
                .collect();
            let note = host::run(
                "drawing.note.add",
                json!({
                    "anchor": { "edge": { "view": view.id, "edge": rim } },
                    "at": [view.size[0] / 2.0 + 8.0, view.size[1] / 2.0 + 8.0],
                    "content": [{ "text": content }],
                    "cap_mm": CAP,
                    "at_edge": "picked",
                }),
            )?;
            let id = note["note"].as_str().unwrap_or_default().to_string();
            settle(&id, &view, this.mouth())?;
            let id = radial(&id, &view.id, hole)?;
            if shelf(&id, &view.id)? {
                say(&format!("Подпись поставлена: {}.", one_line(&content)))
            } else {
                say(NO_FONT)
            }
        }
    };
    restore(before)?;
    Ok(reply)
}

pub fn update() -> Result<Value, PluginError> {
    let holes = model_holes()?;
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| d["id"].clone());
    let (mut changed, mut same, mut lost) = (0u32, 0u32, 0u32);
    let mut unshelved = false;
    for drawing in &drawings {
        super::mass::open(&drawing["id"])?;
        let inspected = host::run("drawing.inspect", json!({}))?;
        for symbol in inspected["symbols"].as_array().into_iter().flatten() {
            let Some(note) = symbol["name"].as_str().and_then(|n| n.strip_prefix(SHELF)) else {
                continue;
            };
            let remove = || {
                host::run(
                    "drawing.symbol.delete",
                    json!({ "symbol": symbol["id"], "placements": "delete" }),
                )
            };
            // Заметку удалили руками: полка без неё не нужна.
            let Ok(info) = host::run("drawing.note.inspect", json!({ "note": note })) else {
                remove()?;
                continue;
            };
            let view = info["record"]["anchor"]["edge"]["view"].clone();
            let hole = if info["status"] == "ok" {
                let along = host::run("drawing.view.inspect", json!({ "view": view }))?;
                match (
                    point(&info["point"]),
                    point(&along["direction"]["direction"]),
                ) {
                    (Some(tip), Some(direction)) => holes.iter().find(|hole| {
                        let (Some(center), Some(axis), Some(this)) =
                            (point(&hole["center"]), point(&hole["axis"]), shape(hole))
                        else {
                            return false;
                        };
                        dot(axis, direction).abs() > 0.999
                            && (off_axis(tip, center, axis) - this.mouth() / 2.0).abs() < 0.05
                    }),
                    _ => None,
                }
            } else {
                None
            };
            let Some((hole, content)) = hole.and_then(|hole| Some((hole, text(&holes, hole)?)))
            else {
                lost += 1;
                continue;
            };
            if info["record"]["content"][0]["text"] == content.as_str() {
                same += 1;
            } else {
                host::run(
                    "drawing.note.edit",
                    json!({ "note": note, "set": { "content": [{ "text": content }] } }),
                )?;
                changed += 1;
            }
            // Текст или его место могли измениться, полка ставится заново.
            remove()?;
            let note = radial(note, &view, hole)?;
            unshelved |= !shelf(&note, &view)?;
        }
    }
    restore(before)?;
    let mut message = format!("Подписей отверстий: обновлено {changed}, без изменений {same}.");
    if lost > 0 {
        message += &format!(" Не найдено отверстие у {lost}: проверьте эти выноски.");
    }
    if unshelved {
        message = format!("{message} {NO_FONT}");
    }
    Ok(say(&message))
}

/// Отверстия, названные подписями на открытом чертеже: вид, тело и диаметры из подписи.
pub(super) fn labelled() -> Result<Vec<Labelled>, PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    let notes: Vec<&str> = inspected["symbols"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|symbol| symbol["name"].as_str()?.strip_prefix(SHELF))
        .collect();
    if notes.is_empty() {
        return Ok(Vec::new());
    }
    let holes = model_holes()?;
    let mut found = Vec::new();
    for note in notes {
        let Ok(info) = host::run("drawing.note.inspect", json!({ "note": note })) else {
            continue;
        };
        let record = &info["record"];
        for hole in &holes {
            let (Some(content), Some(this), Some(id)) = (
                text(&holes, hole),
                shape(hole),
                hole["source_feature"]["id"].as_u64(),
            ) else {
                continue;
            };
            if record["content"][0]["text"] == content.as_str() {
                let mut diameters = vec![this.diameter, this.mouth()];
                diameters.dedup();
                found.push(Labelled {
                    view: record["anchor"]["edge"]["view"].clone(),
                    body: hole["body"].clone(),
                    feature: id,
                    diameters,
                });
            }
        }
    }
    Ok(found)
}

/// Отверстие, названное подписью.
pub(super) struct Labelled {
    pub view: Value,
    pub body: Value,
    /// Номер элемента модели, который сделал отверстие.
    pub feature: u64,
    pub diameters: Vec<f64>,
}

fn restore(before: Option<Value>) -> Result<(), PluginError> {
    match before {
        Some(id) => super::mass::open(&id),
        None => host::run("drawing.close", json!({})).map(|_| ()),
    }
}

fn one_line(content: &str) -> String {
    content.replace(['\n', '\u{a0}'], " ").trim().to_string()
}

fn say(message: &str) -> Value {
    host::say(message);
    json!({ "message": message })
}

#[cfg(test)]
mod tests {
    use super::{Busy, clearance};
    use serde_json::json;

    /// Размерная линия через место подписи: подпись поднимается выше неё.
    #[test]
    fn label_rises_above_a_dimension() {
        let mut busy = Busy::default();
        busy.add(&json!({ "dimension_lines": [[[0.0, 105.0], [200.0, 105.0]]] }));
        let layout = json!({
            "text_box": [[60.0, 100.0], [70.0, 100.0], [70.0, 112.0], [60.0, 112.0]],
            "arrows": [{ "tip": [50.0, 60.0] }],
            "leaders": [[[50.0, 60.0], [54.0, 106.0], [59.0, 106.0]]],
        });
        let found = clearance(&busy, &layout);
        assert!(found.is_some_and(|[_, dy]| dy >= 6.0), "{found:?}");
    }
}
