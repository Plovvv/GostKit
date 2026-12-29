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

const SHELF: &str = "gostkit-shelf ";
const CAP: f64 = 5.0;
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
fn model_holes() -> Result<Vec<Value>, PluginError> {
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
fn selected() -> Result<Option<(Point, Point, Value)>, PluginError> {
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
fn settle(note: &str, view: &View) -> Result<(), PluginError> {
    let info = host::run("drawing.note.inspect", json!({ "note": note }))?;
    let place = host::run("drawing.view.inspect", json!({ "view": view.id }))?;
    let bounds = &place["boundary_mm"];
    let (Some(tip), Some(min), Some(max)) = (
        info["layout"]["arrows"][0]["tip"][0].as_f64(),
        bounds["min"][0].as_f64(),
        bounds["max"][0].as_f64(),
    ) else {
        return Ok(());
    };
    let left = tip + 8.0;
    let Some((from, to)) = text_sides(&info["layout"]) else {
        return Ok(());
    };
    let right = left + (to - from);
    let mut taken = 0;
    for other in &view.notes {
        let other = host::run("drawing.note.inspect", json!({ "note": other }))?;
        // Запас на площадку и промежуток между подписями.
        if text_sides(&other["layout"]).is_some_and(|(a, b)| a - 8.0 < right && b + 8.0 > left) {
            taken += 1;
        }
    }
    let at = [
        left - (min + max) / 2.0,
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
            settle(&id, &view)?;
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
            let Some(content) = hole.and_then(|hole| text(&holes, hole)) else {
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
            unshelved |= !shelf(note, &view)?;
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
