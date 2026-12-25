//! «Диаметры по ГОСТ»: ставит число диаметра окружности на горизонтальную полку
//! (ГОСТ 2.307-2011, п. 5.30, рисунки 36 и 37).
//!
//! Сам размер остаётся размером SolidCraft: число следует за моделью. Полки у такого размера в
//! SolidCraft 0.71.0 нет, поэтому плагин переставляет число так, чтобы линия приходила под него
//! сбоку, и дорисовывает горизонтальный отрезок условным обозначением. Отрезок сам не двигается:
//! после изменения модели или переноса числа руками его переставляет повторное нажатие.
//!
//! Выноска SolidCraft всегда смотрит в середину текста, а полка должна быть под числом. Поэтому к
//! числу добавлены пустые строки: сверху, когда выноска идёт вверх, и снизу, когда вниз.

use crate::craft::plugin::types::PluginError;
use crate::host;
use serde_json::{Value, json};

/// Начало имени обозначения-полки; дальше идёт номер размера.
const SHELF: &str = "gostkit-diameter ";
/// Зазор между низом цифр и полкой, мм бумаги. Числа в ГОСТ 2.307 для него нет; с меньшим
/// знак «Ø», который спускается ниже цифр, касается полки.
const CLEAR: f64 = 1.0;
/// Окружности меньше этой, мм бумаги, получают стрелки снаружи: внутри две стрелки по 3 мм
/// не помещаются (ГОСТ 2.307-2011, пп. 5.21 и 5.30, рисунок 37).
const SMALL: f64 = 8.0;
/// Длина и полуширина стрелки (угол 20°, рисунок 25), мм бумаги.
const ARROW: f64 = 3.0;
const HALF: f64 = 0.53;
/// Наименьшая длина линии от окружности до полки, мм бумаги.
const LEADER: f64 = 5.0;

type Point = [f64; 2];

fn point(value: &Value) -> Option<Point> {
    Some([value[0].as_f64()?, value[1].as_f64()?])
}

/// Середина рамки числа и половины её ширины и высоты.
fn text_box(dimension: &Value) -> Option<(Point, f64, f64)> {
    let corners = dimension["layout"]["text_boxes"][0].as_array()?;
    let points: Vec<Point> = corners.iter().filter_map(point).collect();
    let edge = |i: usize| {
        let values = points.iter().map(|p| p[i]);
        (
            values.clone().fold(f64::INFINITY, f64::min),
            values.fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let ((left, right), (bottom, top)) = (edge(0), edge(1));
    (left <= right).then(|| {
        (
            [(left + right) / 2.0, (bottom + top) / 2.0],
            (right - left) / 2.0,
            (top - bottom) / 2.0,
        )
    })
}

/// Центр и радиус окружности на листе: по концам двух стрелок.
fn circle(dimension: &Value) -> Option<(Point, f64)> {
    let a = point(&dimension["layout"]["arrows"][0]["tip"])?;
    let b = point(&dimension["layout"]["arrows"][1]["tip"])?;
    Some((
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        (a[0] - b[0]).hypot(a[1] - b[1]) / 2.0,
    ))
}

/// Конец размерной линии у числа.
fn line_end(dimension: &Value, text: Point) -> Option<Point> {
    let lines = dimension["layout"]["dimension_lines"].as_array()?;
    lines
        .iter()
        .flat_map(|line| line.as_array().into_iter().flatten())
        .filter_map(point)
        .min_by(|a, b| {
            let far = |p: &Point| (p[0] - text[0]).hypot(p[1] - text[1]);
            far(a).total_cmp(&far(b))
        })
}

/// Текст без пустых строк, добавленных ради полки.
fn bare(own: Option<&str>) -> String {
    let lines: Vec<&str> = own
        .unwrap_or("{value}")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines.join("\n")
}

fn padded(own: &str, up: bool) -> String {
    if up {
        format!(" \n{own}")
    } else {
        format!("{own}\n \n \n ")
    }
}

/// Угол выноски к горизонтали, при котором она кончается на `drop` ниже или выше середины числа,
/// выходя из его рамки сбоку: `tan(a) * half + sin(a) * gap = drop`.
fn slope(drop: f64, half: f64, gap: f64) -> f64 {
    let (mut low, mut high) = (0.0_f64, 1.4_f64);
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if middle.tan() * half + middle.sin() * gap < drop {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

fn line(a: Point, b: Point) -> Value {
    json!({ "type": "line", "a": a, "b": b })
}

/// Стрелка снаружи окружности: остриём в `tip`, основанием в сторону `out`.
fn arrow(tip: Point, out: Point) -> Value {
    let base = [tip[0] + out[0] * ARROW, tip[1] + out[1] * ARROW];
    let side = [-out[1] * HALF, out[0] * HALF];
    let a = [base[0] + side[0], base[1] + side[1]];
    let b = [base[0] - side[0], base[1] - side[1]];
    json!({ "fill": { "path": [line(tip, a), line(a, b), line(b, tip)] } })
}

/// Полка из `from`, а у маленькой окружности ещё стрелки снаружи и хвост линии с дальней
/// стороны. Всё в мм бумаги от начала полки `from`.
fn pieces(from: Point, length: f64, centre: Point, radius: f64, small: bool) -> Vec<Value> {
    let shelf = |path: Vec<Value>| json!({ "stroke": { "path": path, "line": "thin" } });
    let mut pieces = vec![shelf(vec![line([0.0, 0.0], [length, 0.0])])];
    if !small {
        return pieces;
    }
    let c = [centre[0] - from[0], centre[1] - from[1]];
    // Выноска идёт из центра к началу полки.
    let away = (-c[0]).hypot(-c[1]);
    if away <= radius {
        return pieces;
    }
    let u = [-c[0] / away, -c[1] / away];
    let at = |k: f64| [c[0] + u[0] * k, c[1] + u[1] * k];
    pieces.push(arrow(at(radius), u));
    pieces.push(arrow(at(-radius), [-u[0], -u[1]]));
    pieces.push(shelf(vec![line(at(-radius), at(-radius - ARROW - 2.0))]));
    pieces
}

fn inspect(id: &str) -> Result<Value, PluginError> {
    host::run("drawing.dimension.inspect", json!({ "dimension": id }))
}

fn edit(id: &str, set: Value) -> Result<Value, PluginError> {
    host::run(
        "drawing.dimension.edit",
        json!({ "dimension": id, "set": set }),
    )?;
    inspect(id)
}

/// Переставляет число и рисует под ним полку. `false`, если разложить размер не вышло.
fn shelve(id: &str, old: &Value, cap: f64) -> Result<bool, PluginError> {
    let view = &old["record"]["view"];
    let place = host::run("drawing.view.inspect", json!({ "view": view }))?;
    let bounds = &place["boundary_mm"];
    let (Some((centre, radius)), Some((was, ..)), Some(min), Some(max)) = (
        circle(old),
        text_box(old),
        point(&bounds["min"]),
        point(&bounds["max"]),
    ) else {
        return Ok(false);
    };
    // На повёрнутом виде текст лежит вдоль вида, горизонтальной полки под ним не будет.
    if place["rotation"].as_f64().unwrap_or(0.0).abs() > 1e-6 {
        return Ok(false);
    }
    // Число остаётся с той стороны окружности, где его поставили.
    let side = if was[0] < centre[0] - 0.1 { -1.0 } else { 1.0 };
    let up = was[1] >= centre[1] - 0.1;
    let rise = if up { 1.0 } else { -1.0 };
    let text = padded(&bare(old["record"]["override_text"].as_str()), up);

    // Пробное место далеко снаружи: по нему меряются рамка числа и зазор до линии.
    let away = radius + 30.0;
    let probe = [centre[0] + side * away * 0.8, centre[1] + rise * away * 0.6];
    let small = 2.0 * radius < SMALL - 1e-3;
    let mut set = json!({ "override_text": text, "text_to_mm": probe });
    let record = &old["record"];
    let hidden = record["first_end"] == "none" && record["second_end"] == "none";
    if small || hidden {
        let end = if small { "none" } else { "filled_arrow" };
        set["first_end"] = end.into();
        set["second_end"] = end.into();
    }
    let placed = edit(id, set)?;
    let (Some((middle, half, high)), Some(end)) = (text_box(&placed), line_end(&placed, probe))
    else {
        return Ok(false);
    };
    let out = [middle[0] - centre[0], middle[1] - centre[1]];
    let length = out[0].hypot(out[1]);
    let leg = (middle[0] - end[0]).hypot(middle[1] - end[1]);
    let gap = leg - (half * length / out[0].abs()).min(high * length / out[1].abs());

    // Насколько ниже или выше середины всей рамки проходит полка: вверх цифры стоят в нижней
    // строке рамки, вниз в верхней.
    let drop = if up { high + CLEAR } else { high - cap - CLEAR };
    let angle = slope(drop, half, gap);
    let rim = half / angle.cos() + gap;
    let distance = (was[0] - centre[0])
        .hypot(was[1] - centre[1])
        .max(radius + rim + LEADER);
    let target = [
        centre[0] + side * distance * angle.cos(),
        centre[1] + rise * distance * angle.sin(),
    ];
    let placed = edit(id, json!({ "text_to_mm": target }))?;
    let (Some((middle, half, _)), Some(end)) = (text_box(&placed), line_end(&placed, target))
    else {
        return Ok(false);
    };
    let length = middle[0] + side * (half + 0.5) - end[0];
    let symbol = host::run(
        "drawing.symbol.define",
        json!({
            "name": format!("{SHELF}{id}"),
            "pieces": pieces(end, length, centre, radius, small),
        }),
    )?;
    let at = [
        end[0] - (min[0] + max[0]) / 2.0,
        end[1] - (min[1] + max[1]) / 2.0,
    ];
    host::run(
        "drawing.symbol.place",
        json!({ "symbol": symbol["symbol"], "anchor": { "view": view }, "at": at }),
    )?;
    Ok(true)
}

/// Выделенные размеры диаметров, а без выделения все на открытом чертеже.
/// Возвращает число поставленных на полку и пропущенных.
pub(super) fn convert_all(picked: &[String]) -> Result<(usize, usize), PluginError> {
    let drawing = host::run("drawing.inspect", json!({}))?;
    let ids: Vec<&str> = drawing["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|sheet| sheet["views"].as_array().into_iter().flatten())
        .flat_map(|view| view["dimensions"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let chosen = |id: &str| picked.is_empty() || picked.iter().any(|p| p == id);
    // Прежние полки выбранных размеров и полки удалённых размеров убираются.
    for symbol in drawing["symbols"].as_array().into_iter().flatten() {
        let Some(id) = symbol["name"].as_str().and_then(|n| n.strip_prefix(SHELF)) else {
            continue;
        };
        if chosen(id) || !ids.contains(&id) {
            host::run(
                "drawing.symbol.delete",
                json!({ "symbol": symbol["id"], "placements": "delete" }),
            )?;
        }
    }
    let (mut done, mut skipped) = (0, 0);
    for id in ids.into_iter().filter(|id| chosen(id)) {
        let old = inspect(id)?;
        if old["record"]["kind"]["radial"]["diameter"] != true {
            continue;
        }
        let cap = old["record"]["text_height"]
            .as_f64()
            .or_else(|| drawing["text_height"].as_f64())
            .unwrap_or(3.5);
        if shelve(id, &old, cap)? {
            done += 1;
        } else {
            skipped += 1;
        }
    }
    Ok((done, skipped))
}

/// Что сказать о поставленных на полку и пропущенных.
pub(super) fn report(done: usize, skipped: usize) -> String {
    match (done, skipped) {
        (0, 0) => "Размеров диаметра окружности на чертеже нет.".to_string(),
        (_, 0) => format!("Диаметры на полке: {done}."),
        _ => format!("На полке: {done}. Не получилось: {skipped} (повёрнутый вид?)."),
    }
}

pub fn run() -> Result<Value, PluginError> {
    let selection = host::run("selection.get", json!({ "detail": false }))?;
    let picked: Vec<String> = selection["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["kind"] == "drawing")
        .filter_map(|item| item["object"].as_str().map(str::to_string))
        .collect();
    let list = host::run("drawing.list", json!({}))?;
    let open = list["drawings"]
        .as_array()
        .is_some_and(|d| d.iter().any(|d| d["open"] == true));
    let (done, skipped, message) = if open {
        let (done, skipped) = convert_all(&picked)?;
        (done, skipped, report(done, skipped))
    } else {
        (0, 0, "Откройте чертёж и нажмите ещё раз.".to_string())
    };
    host::say(&message);
    Ok(json!({ "dimensions": done, "skipped": skipped, "message": message }))
}
