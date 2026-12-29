//! «Диаметры по ГОСТ»: ставит числа диаметров и радиусов на горизонтальную полку
//! (ГОСТ 2.307-2011, п. 5.30, рисунки 36 и 37; радиусы п. 5.37, рисунки 45 и 46). Полка не
//! обязательна, но так все они выглядят одинаково.
//!
//! Сам размер остаётся размером SolidCraft: число следует за моделью. Полки у такого размера в
//! SolidCraft 0.71.0 нет, поэтому плагин переставляет число так, чтобы линия приходила под него
//! сбоку, и дорисовывает горизонтальный отрезок условным обозначением. Отрезок сам не двигается:
//! после изменения модели или переноса числа руками его переставляет повторное нажатие.
//!
//! Выноска SolidCraft всегда смотрит в середину текста, а полка должна быть под числом. Поэтому к
//! числу добавлены пустые строки: одна сверху, когда выноска идёт вверх, и две снизу, когда вниз.
//! «N отв.» стоит второй строкой и оказывается под полкой (п. 5.42).

use super::circles::{self, is_count, without_count};
use super::roughness::ratio;
use crate::craft::plugin::types::PluginError;
use crate::host;
use serde_json::{Value, json};
use std::collections::BTreeMap;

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
/// Центры окружностей ближе этого на листе, мм, считаются одним центром.
const CONCENTRIC: f64 = 0.1;

type Point = [f64; 2];

/// Место числа у соосных окружностей: сторона, вверх ли, радиус наибольшей из них.
type Spot = (f64, bool, f64);

/// С какой стороны и выше или ниже центра сейчас стоит число.
fn quarter(centre: Point, text: Point) -> (f64, bool) {
    let side = if text[0] < centre[0] - 0.1 { -1.0 } else { 1.0 };
    (side, text[1] >= centre[1] - 0.1)
}

/// Разводит числа соосных окружностей по четвертям, за наибольшую из них: иначе их линии идут
/// почти по одной прямой и пересекают числа друг друга (ГОСТ 2.307-2011, пп. 5.31 и 5.36).
/// Трогаются только те группы, где радиус только что стал диаметром: расставленное раньше
/// остаётся на месте.
fn spread(dimensions: &[(&str, Value)], fresh: &[String]) -> BTreeMap<String, Spot> {
    let mut left: Vec<(&str, &Value, Point, f64, Point)> = dimensions
        .iter()
        .filter_map(|(id, old)| {
            // Здесь только диаметры, масштаб им не нужен.
            let (centre, radius) = circle(old, 1.0)?;
            let (text, ..) = text_box(old)?;
            Some((*id, &old["record"]["view"], centre, radius, text))
        })
        .collect();
    left.sort_by(|a, b| b.3.total_cmp(&a.3));
    let mut spots = BTreeMap::new();
    while let Some(&(_, view, centre, outer, text)) = left.first() {
        let (group, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|m| {
            m.1 == view && (m.2[0] - centre[0]).hypot(m.2[1] - centre[1]) < CONCENTRIC
        });
        left = rest;
        if group.len() < 2 || !group.iter().any(|m| fresh.iter().any(|f| f == m.0)) {
            continue;
        }
        // Наибольшая окружность остаётся в своей четверти, остальные идут по кругу от неё.
        let (side, up) = quarter(centre, text);
        let turns = [(side, up), (-side, up), (-side, !up), (side, !up)];
        for (member, (side, up)) in group.iter().zip(turns.into_iter().cycle()) {
            spots.insert(member.0.to_string(), (side, up, outer));
        }
    }
    spots
}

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

/// Диаметр ли это. Иначе радиус: у него одна стрелка, а линия начинается в центре дуги.
fn is_diameter(dimension: &Value) -> bool {
    dimension["record"]["kind"]["radial"]["diameter"] == true
}

/// Центр и радиус окружности на листе: у диаметра по концам двух стрелок, у радиуса по стрелке,
/// направлению линии и масштабу `scale`. Начало линии радиуса не всегда центр: когда число стоит
/// близко к нему, SolidCraft укорачивает линию.
fn circle(dimension: &Value, scale: f64) -> Option<(Point, f64)> {
    let a = point(&dimension["layout"]["arrows"][0]["tip"])?;
    if !is_diameter(dimension) {
        let start = point(&dimension["layout"]["dimension_lines"][0][0])?;
        let radius = dimension["value"].as_f64()? * scale;
        return Some((centre_of(a, start, radius)?, radius));
    }
    let b = point(&dimension["layout"]["arrows"][1]["tip"])?;
    Some((
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        (a[0] - b[0]).hypot(a[1] - b[1]) / 2.0,
    ))
}

/// Центр дуги: на луче от стрелки `tip` к точке `inner` той же линии, на расстоянии радиуса.
fn centre_of(tip: Point, inner: Point, radius: f64) -> Option<Point> {
    let away = [inner[0] - tip[0], inner[1] - tip[1]];
    let length = away[0].hypot(away[1]);
    (length > 1e-6).then(|| {
        [
            tip[0] + away[0] / length * radius,
            tip[1] + away[1] / length * radius,
        ]
    })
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

/// Текст с количеством отверстий под числом. Своё «отв.» человека не переделывается.
fn counted(own: &str, count: Option<usize>) -> String {
    let Some(n) = count else {
        return own.to_string();
    };
    // Прежнее количество (своей строкой или перед числом) пишется заново.
    let mut lines: Vec<&str> = own
        .lines()
        .filter(|line| !is_count(line))
        .map(without_count)
        .collect();
    if lines.iter().any(|line| line.contains("отв")) {
        return own.to_string();
    }
    let below = format!("{n} отв.");
    lines.insert(lines.len().min(1), &below);
    lines.join("\n")
}

fn padded(own: &str, up: bool) -> String {
    if up {
        format!(" \n{own}")
    } else {
        format!("{own}\n \n ")
    }
}

/// Насколько ниже (выноска вверх) или выше середины всей рамки проходит полка: она идёт под
/// цифрами первой непустой строки. `high` половина высоты рамки, `lines` строк в ней.
fn drop_from_middle(high: f64, cap: f64, lines: usize, up: bool) -> f64 {
    if up {
        // Рамка: от верха прописной первой строки до низа последней.
        let pitch = (2.0 * high - cap) / (lines.max(2) - 1) as f64;
        pitch + cap + CLEAR - high
    } else {
        high - cap - CLEAR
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
fn shelve(
    id: &str,
    old: &Value,
    cap: f64,
    count: Option<usize>,
    spot: Option<Spot>,
) -> Result<bool, PluginError> {
    let view = &old["record"]["view"];
    let place = host::run("drawing.view.inspect", json!({ "view": view }))?;
    let bounds = &place["boundary_mm"];
    let (Some((centre, radius)), Some((was, ..)), Some(min), Some(max)) = (
        circle(
            old,
            place["settings"]["scale"]["value"]
                .as_str()
                .and_then(ratio)
                .unwrap_or(1.0),
        ),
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
    let (side, up, outer) = spot.unwrap_or_else(|| {
        let (side, up) = quarter(centre, was);
        (side, up, radius)
    });
    let rise = if up { 1.0 } else { -1.0 };
    let own = bare(old["record"]["override_text"].as_str());
    let text = padded(&counted(&own, count), up);

    // Пробное место далеко снаружи: по нему меряются рамка числа и зазор до линии.
    let away = radius + 30.0;
    let probe = [centre[0] + side * away * 0.8, centre[1] + rise * away * 0.6];
    let diameter = is_diameter(old);
    // Стрелку радиуса SolidCraft и сам ставит снаружи, когда внутри тесно.
    let small = diameter && 2.0 * radius < SMALL - 1e-3;
    let mut set = json!({ "override_text": text, "text_to_mm": probe });
    let record = &old["record"];
    let hidden = record["first_end"] == "none" && record["second_end"] == "none";
    if diameter && (small || hidden) {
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

    let drop = drop_from_middle(high, cap, text.lines().count(), up);
    let angle = slope(drop, half, gap);
    let rim = half / angle.cos() + gap;
    let distance = (was[0] - centre[0])
        .hypot(was[1] - centre[1])
        .max(outer + rim + LEADER);
    let target = [
        centre[0] + side * distance * angle.cos(),
        centre[1] + rise * distance * angle.sin(),
    ];
    let placed = edit(id, json!({ "text_to_mm": target }))?;
    let (Some((middle, half, _)), Some(end)) = (text_box(&placed), line_end(&placed, target))
    else {
        return Ok(false);
    };
    // Дуга не доходит до выноски: SolidCraft дотянул бы её выносной линией. Число остаётся
    // как было (ГОСТ 2.307 это допускает, рисунки 45 и 46).
    let stretched = |d: &Value| {
        d["layout"]["extension_lines"]
            .as_array()
            .is_some_and(|l| !l.is_empty())
    };
    if !diameter && stretched(&placed) && !stretched(old) {
        let text = &record["override_text"];
        let text = if text.is_null() {
            json!("{value}")
        } else {
            text.clone()
        };
        edit(id, json!({ "override_text": text, "text_to_mm": was }))?;
        return Ok(false);
    }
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

/// Что сделано на чертеже.
#[derive(Default)]
pub(super) struct Done {
    pub shelved: usize,
    pub skipped: usize,
    pub diameters: usize,
    pub removed: usize,
}

fn dimensions(drawing: &Value) -> Vec<&str> {
    drawing["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|sheet| sheet["views"].as_array().into_iter().flatten())
        .flat_map(|view| view["dimensions"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect()
}

/// Выделенные размеры окружностей, а без выделения все на открытом чертеже.
pub(super) fn convert_all(picked: &[String]) -> Result<Done, PluginError> {
    let chosen = |id: &str| picked.is_empty() || picked.iter().any(|p| p == id);
    let before = host::run("drawing.inspect", json!({}))?;
    let targets: Vec<&str> = dimensions(&before)
        .into_iter()
        .filter(|id| chosen(id))
        .collect();
    let prepared = circles::prepare(
        before["id"].as_str().unwrap_or_default(),
        &targets,
        picked.is_empty(),
    )?;
    // Повторных размеров на чертеже уже нет, список читается заново.
    let drawing = host::run("drawing.inspect", json!({}))?;
    let ids = dimensions(&drawing);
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
    let mut done = Done {
        diameters: prepared.diameters.len(),
        removed: prepared.removed,
        ..Done::default()
    };
    let mut circles = Vec::new();
    for id in ids.into_iter().filter(|id| chosen(id)) {
        let old = inspect(id)?;
        if old["record"]["kind"]["radial"].is_object() {
            circles.push((id, old));
        }
    }
    // Диаметры вперёд: соосные разводятся только между собой.
    circles.sort_by_key(|(_, old)| !is_diameter(old));
    let diameters = circles.partition_point(|(_, old)| is_diameter(old));
    let spots = spread(&circles[..diameters], &prepared.diameters);
    for (id, old) in &circles {
        let cap = old["record"]["text_height"]
            .as_f64()
            .or_else(|| drawing["text_height"].as_f64())
            .unwrap_or(3.5);
        let (count, spot) = (prepared.counts.get(*id), spots.get(*id));
        if shelve(id, old, cap, count.copied(), spot.copied())? {
            done.shelved += 1;
        } else {
            done.skipped += 1;
        }
    }
    Ok(done)
}

/// Что сказать о поставленных на полку и пропущенных.
pub(super) fn report(done: &Done) -> String {
    let mut message = match (done.shelved, done.skipped) {
        (0, 0) => "Размеров радиуса и диаметра на чертеже нет.".to_string(),
        (n, 0) => format!("Размеры на полке: {n}."),
        (n, skipped) => format!("На полке: {n}. Не получилось: {skipped} (повёрнутый вид?)."),
    };
    if done.diameters > 0 {
        message += &format!(" Радиусы окружностей стали диаметрами: {}.", done.diameters);
    }
    if done.removed > 0 {
        message += &format!(" Убрано повторных размеров отверстий: {}.", done.removed);
    }
    message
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
    let (done, message) = if open {
        let done = convert_all(&picked)?;
        let message = report(&done);
        (done, message)
    } else {
        (
            Done::default(),
            "Откройте чертёж и нажмите ещё раз.".to_string(),
        )
    };
    host::say(&message);
    Ok(json!({
        "dimensions": done.shelved,
        "skipped": done.skipped,
        "diameters": done.diameters,
        "removed": done.removed,
        "message": message,
    }))
}

#[cfg(test)]
mod tests {
    use super::centre_of;

    /// Линия радиуса укорочена и начинается не в центре: центр всё равно находится.
    #[test]
    fn centre_of_a_shortened_radius_line() {
        let found = centre_of([100.0, 188.0], [79.0, 167.0], 40.0);
        assert!(found.is_some_and(|[x, y]| (x - 71.7).abs() < 0.1 && (y - 159.7).abs() < 0.1));
        assert_eq!(centre_of([1.0, 1.0], [1.0, 1.0], 5.0), None);
    }
}
