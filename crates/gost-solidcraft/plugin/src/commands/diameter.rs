//! «Диаметры по ГОСТ»: переделывает размеры диаметров окружностей на чертеже.
//!
//! SolidCraft 0.71.0 пишет число такого размера горизонтально на конце линии, без полки. По
//! ГОСТ 2.307-2011 (пп. 5.24, 5.30, рисунки 36 и 37) число стоит над размерной линией и вдоль неё,
//! внутри окружности или на продолжении линии. Так программа рисует только линейный размер,
//! поэтому размер диаметра заменяется линейным между двумя точками той же окружности. Он так же
//! следит за моделью.

use crate::craft::plugin::types::PluginError;
use crate::host;
use serde_json::{Map, Value, json};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

/// Зазор между числом и центром окружности или между числом и стрелкой, мм бумаги.
const GAP: f64 = 1.5;
/// Зазор между окружностью и числом, когда оно стоит снаружи, мм бумаги.
const OUTSIDE: f64 = 2.5;

type Point = [f64; 3];

fn point<const N: usize>(value: &Value) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for (i, x) in out.iter_mut().enumerate() {
        *x = value[i].as_f64()?;
    }
    Some(out)
}

fn zip<const N: usize>(a: [f64; N], b: [f64; N], f: impl Fn(f64, f64) -> f64) -> [f64; N] {
    std::array::from_fn(|i| f(a[i], b[i]))
}

fn add<const N: usize>(a: [f64; N], b: [f64; N]) -> [f64; N] {
    zip(a, b, |a, b| a + b)
}

fn sub<const N: usize>(a: [f64; N], b: [f64; N]) -> [f64; N] {
    zip(a, b, |a, b| a - b)
}

fn scale<const N: usize>(a: [f64; N], k: f64) -> [f64; N] {
    a.map(|x| x * k)
}

fn dot<const N: usize>(a: [f64; N], b: [f64; N]) -> f64 {
    (0..N).map(|i| a[i] * b[i]).sum()
}

fn len<const N: usize>(a: [f64; N]) -> f64 {
    dot(a, a).sqrt()
}

/// Целая окружность среди рёбер тела: центр и радиус.
fn circle(edge: &Value) -> Option<(Point, f64)> {
    let (start, mid, end) = (
        point::<3>(&edge["start"])?,
        point::<3>(&edge["mid"])?,
        point::<3>(&edge["end"])?,
    );
    let radius = len(sub(start, mid)) / 2.0;
    let whole =
        len(sub(start, end)) < 1e-6 && (edge["length"].as_f64()? - 2.0 * PI * radius).abs() < 1e-3;
    whole.then(|| (scale(add(start, mid), 0.5), radius))
}

/// Есть ли внутри окружности соосная, меньшая: число в середине легло бы на неё.
fn has_inner(edges: &[Value], centre: Point, radius: f64, axis: Point) -> bool {
    edges.iter().filter_map(circle).any(|(c, r)| {
        let d = sub(c, centre);
        let across = sub(d, scale(axis, dot(d, axis) / dot(axis, axis)));
        r < radius - 1e-3 && len(across) < 1e-3
    })
}

/// Угол размерной линии на виде. Число в секторе 30° левее вертикали читалось бы неудобно
/// (ГОСТ 2.307-2011, п. 5.27, рисунок 32): оттуда линия отклоняется до 45° от вертикали.
fn readable(angle: f64) -> f64 {
    let half = angle.rem_euclid(PI);
    if half > FRAC_PI_2 + 0.02 && half < FRAC_PI_2 + PI / 6.0 {
        angle - half + 3.0 * FRAC_PI_4
    } else {
        angle
    }
}

/// Свой текст радиального размера пишет знак диаметра сам, линейного нет.
fn retext(own: Option<&str>) -> String {
    let own = own.unwrap_or("{value}");
    if own.contains("Ø{value}") {
        own.to_string()
    } else {
        own.replace("{value}", "Ø{value}")
    }
}

fn inspect(id: &str) -> Result<Value, PluginError> {
    host::run("drawing.dimension.inspect", json!({ "dimension": id }))
}

fn delete(drawing: &Value, id: &str) -> Result<(), PluginError> {
    let item = json!({ "type": "drawing", "drawing": drawing, "object": id });
    host::run("selection.delete", json!({ "items": [item] }))?;
    Ok(())
}

/// Середина числа и длина его рамки на листе.
fn text_box(dimension: &Value) -> Option<([f64; 2], f64)> {
    let corners = &dimension["layout"]["text_boxes"][0];
    let p: Vec<[f64; 2]> = (0..4).filter_map(|i| point(&corners[i])).collect();
    let [a, b, c, _] = p.as_slice() else {
        return None;
    };
    Some((scale(add(*a, *c), 0.5), len(sub(*b, *a))))
}

/// Концы стрелок на листе: сначала та, у которой стоит число.
fn tips(dimension: &Value) -> Option<([f64; 2], [f64; 2])> {
    let arrows = &dimension["layout"]["arrows"];
    let first = usize::from(arrows[0]["end"] == "second");
    Some((
        point(&arrows[first]["tip"])?,
        point(&arrows[1 - first]["tip"])?,
    ))
}

/// Заменяет один размер. `false`, если этот вид размера переделать нечем.
fn convert(drawing: &Value, id: &str, old: &Value) -> Result<bool, PluginError> {
    let record = &old["record"];
    let radial = &record["kind"]["radial"];
    let edge = &radial["edge"];
    // Окружности деталей внутри сборки заданы в координатах своей детали: пока не переделываются.
    if radial["diameter"] != true || edge["path"].as_array().is_some_and(|p| !p.is_empty()) {
        return Ok(false);
    }
    let view = host::run("drawing.view.inspect", json!({ "view": record["view"] }))?;
    let from_file = drawing["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| s["id"] == view["source"] && s["path"].is_string());
    let axes = &view["direction"];
    let (Some(x), Some(y), Some(axis)) = (
        point::<3>(&axes["x"]),
        point::<3>(&axes["y"]),
        point::<3>(&axes["direction"]),
    ) else {
        return Ok(false);
    };
    if from_file {
        return Ok(false);
    }
    let reply = host::run("model.edges", json!({ "body": edge["body"] }))?;
    let edges = reply["edges"].as_array().cloned().unwrap_or_default();
    let mut named = edges.iter().filter(|e| e["name"] == edge["name"]);
    let (Some(found), None) = (named.next(), named.next()) else {
        return Ok(false);
    };
    let Some((centre, radius)) = circle(found) else {
        return Ok(false);
    };
    let value = old["value"].as_f64().unwrap_or(0.0);
    let Some((near, far)) = tips(old) else {
        return Ok(false);
    };
    if (value - 2.0 * radius).abs() > 1e-3 {
        return Ok(false);
    }
    let rotation = view["rotation"].as_f64().unwrap_or(0.0).to_radians();
    let towards = sub(near, far);
    let angle = readable(towards[1].atan2(towards[0]) - rotation);
    let along = [angle.cos(), angle.sin()];
    let spoke = scale(add(scale(x, along[0]), scale(y, along[1])), radius);

    let mut request = Map::new();
    request.insert("view".into(), record["view"].clone());
    request.insert(
        "kind".into(),
        json!({ "linear": {
            "a": sub(centre, spoke),
            "b": add(centre, spoke),
            "direction": { "along": along },
        } }),
    );
    request.insert("offset_mm".into(), 0.into());
    request.insert(
        "override_text".into(),
        retext(record["override_text"].as_str()).into(),
    );
    for key in [
        "decimals",
        "text_height",
        "tolerance",
        "role",
        "first_end",
        "second_end",
    ] {
        if !record[key].is_null() {
            request.insert(key.into(), record[key].clone());
        }
    }
    let added = host::run("drawing.dimension.add", Value::Object(request))?;
    let Some(new) = added["dimension"].as_str() else {
        return Ok(false);
    };

    // Где стоять числу: считается по рамке числа, вставшего посередине.
    let placed = inspect(new)?;
    let (Some((middle, length)), Some((a, b))) = (text_box(&placed), tips(&placed)) else {
        delete(drawing, new)?;
        return Ok(false);
    };
    let on_paper = scale(add(a, b), 0.5);
    let paper_radius = len(sub(a, b)) / 2.0;
    let dir = angle + rotation;
    let dir = [dir.cos(), dir.sin()];
    let lift = sub(middle, on_paper);
    let lift = sub(lift, scale(dir, dot(lift, dir)));
    let inside = paper_radius >= length + GAP && !has_inner(&edges, centre, radius, axis);
    let along_line = if inside {
        length / 2.0 + GAP
    } else {
        paper_radius + OUTSIDE + length / 2.0
    };
    let target = add(add(on_paper, scale(dir, along_line)), lift);
    host::run(
        "drawing.dimension.edit",
        json!({ "dimension": new, "set": { "text_to_mm": target } }),
    )?;
    delete(drawing, id)?;
    Ok(true)
}

/// Выделенные размеры диаметров, а без выделения все на открытом чертеже.
/// Возвращает число переделанных и пропущенных.
pub(super) fn convert_all(picked: &[String]) -> Result<(usize, usize), PluginError> {
    let drawing = host::run("drawing.inspect", json!({}))?;
    let ids: Vec<String> = drawing["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|sheet| sheet["views"].as_array().into_iter().flatten())
        .flat_map(|view| view["dimensions"].as_array().into_iter().flatten())
        .filter_map(|id| id.as_str().map(str::to_string))
        .filter(|id| picked.is_empty() || picked.contains(id))
        .collect();
    let (mut done, mut skipped) = (0, 0);
    for id in &ids {
        let old = inspect(id)?;
        if old["record"]["kind"]["radial"]["diameter"] != true {
            continue;
        }
        if convert(&drawing["id"], id, &old)? {
            done += 1;
        } else {
            skipped += 1;
        }
    }
    Ok((done, skipped))
}

/// Что сказать о переделанных и пропущенных.
pub(super) fn report(done: usize, skipped: usize) -> String {
    match (done, skipped) {
        (0, 0) => "Переделывать нечего: все диаметры уже по ГОСТ.".to_string(),
        (_, 0) => format!("Диаметры по ГОСТ, переделано: {done}."),
        _ => {
            format!("Переделано: {done}. Не получилось: {skipped} (дуга или деталь внутри сборки).")
        }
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
