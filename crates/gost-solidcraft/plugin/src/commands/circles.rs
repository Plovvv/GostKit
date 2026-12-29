//! Подготовка размеров окружностей перед полкой:
//!
//! - размер целой окружности, пришедший из модели радиусом, становится диаметром (иначе радиусы
//!   соосных окружностей ложатся на одну прямую, а это запрещает ГОСТ 2.307-2011, п. 5.36);
//! - у одинаковых отверстий количество пишется один раз: «6 отв. Ø11», а повторные размеры
//!   убираются (ГОСТ 2.307-2011, пп. 5.45 и 5.47). Отверстия на разных поверхностях считаются
//!   отдельно (п. 5.54).
//!
//! Всё берётся из модели, и при любом сомнении размер не меняется.

use super::holes::{self, Labelled};
use super::roughness::ratio;
use crate::craft::plugin::types::PluginError;
use crate::host;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Больше рёбер у тела не перебирается: тогда радиус остаётся радиусом.
const EDGES: usize = 3000;
/// Совпадение длин в модели, мм.
const SAME: f64 = 1e-3;

/// Круглые рёбра тела: радиус, целая ли это окружность и её центр в модели.
type Rounds = Vec<(f64, bool, Option<[f64; 3]>)>;

fn rounds(body: &str) -> Option<Rounds> {
    let mut found = Vec::new();
    for index in 0..EDGES {
        let item = json!({ "type": "edge", "body": body, "index": index });
        // Ошибка здесь значит, что рёбра кончились.
        let Ok(reply) = host::run("inspect.measure", json!({ "items": [item] })) else {
            return Some(found);
        };
        let edge = &reply["items"][0];
        if let (Some(radius), Some(kind)) = (edge["radius"].as_f64(), edge["round"].as_str()) {
            found.push((radius, kind == "circle", vector(&edge["center"])));
        }
    }
    None
}

/// Радиус принадлежит только целым окружностям: ни одной дуги такого радиуса у тела нет.
fn only_circles(rounds: &Rounds, radius: f64) -> bool {
    let mut same = rounds.iter().filter(|(r, ..)| (r - radius).abs() < SAME);
    same.clone().next().is_some() && same.all(|(_, circle, _)| *circle)
}

/// У тела есть и дуги того же радиуса (скругление рядом с бобышкой): тогда смотрим только на те
/// рёбра, которые на этом виде лежат под стрелкой размера.
fn points_at_circle(rounds: &Rounds, radius: f64, dimension: &Value) -> bool {
    let view = &dimension["record"]["view"];
    let Ok(info) = host::run("drawing.view.inspect", json!({ "view": view })) else {
        return false;
    };
    let tip = &dimension["layout"]["arrows"][0]["tip"];
    let (Some(tip_x), Some(tip_y), Some(sheet)) =
        (tip[0].as_f64(), tip[1].as_f64(), Projection::of(&info))
    else {
        return false;
    };
    let mut under = rounds.iter().filter(|(r, _, center)| {
        (r - radius).abs() < SAME
            && center.is_some_and(|c| {
                let [x, y] = sheet.point(c);
                ((tip_x - x).hypot(tip_y - y) - r * sheet.scale).abs() < 0.1
            })
    });
    under.clone().next().is_some() && under.all(|(_, circle, _)| *circle)
}

/// Куда на листе попадает точка модели.
struct Projection {
    x: [f64; 3],
    y: [f64; 3],
    origin: [f64; 3],
    /// Середина вида в осях вида и на листе.
    model: [f64; 2],
    sheet: [f64; 2],
    scale: f64,
    turn: f64,
}

impl Projection {
    fn of(info: &Value) -> Option<Projection> {
        let direction = &info["direction"];
        let middle = |of: &Value| {
            let side = |i: usize| Some((of["min"][i].as_f64()? + of["max"][i].as_f64()?) / 2.0);
            Some([side(0)?, side(1)?])
        };
        Some(Projection {
            x: vector(&direction["x"])?,
            y: vector(&direction["y"])?,
            origin: vector(&direction["origin"])?,
            model: middle(&info["extents"])?,
            sheet: middle(&info["boundary_mm"])?,
            scale: ratio(info["settings"]["scale"]["value"].as_str()?)?,
            turn: info["rotation"].as_f64().unwrap_or(0.0).to_radians(),
        })
    }

    fn point(&self, p: [f64; 3]) -> [f64; 2] {
        let d = [
            p[0] - self.origin[0],
            p[1] - self.origin[1],
            p[2] - self.origin[2],
        ];
        let v = [
            (dot(d, self.x) - self.model[0]) * self.scale,
            (dot(d, self.y) - self.model[1]) * self.scale,
        ];
        let (sin, cos) = self.turn.sin_cos();
        [
            self.sheet[0] + v[0] * cos - v[1] * sin,
            self.sheet[1] + v[0] * sin + v[1] * cos,
        ]
    }
}

/// Делает диаметрами радиусы целых окружностей и возвращает номера таких размеров.
fn to_diameters(ids: &[&str]) -> Result<Vec<String>, PluginError> {
    let mut bodies: BTreeMap<String, Option<Rounds>> = BTreeMap::new();
    let mut changed = Vec::new();
    for id in ids {
        let old = host::run("drawing.dimension.inspect", json!({ "dimension": id }))?;
        let radial = &old["record"]["kind"]["radial"];
        let plain = old["record"]["override_text"].is_null();
        let shown = old["text"].as_str().is_some_and(|t| t.starts_with('R'));
        // Размеры деталей внутри сборки не трогаются: их рёбра так не перебрать.
        let own = radial["edge"]["path"]
            .as_array()
            .is_none_or(|p| p.is_empty());
        let (Some(body), Some(radius)) = (radial["edge"]["body"].as_str(), old["value"].as_f64())
        else {
            continue;
        };
        if radial["diameter"] == true || !plain || !shown || !own {
            continue;
        }
        let edges = bodies
            .entry(body.to_string())
            .or_insert_with(|| rounds(body));
        if edges
            .as_ref()
            .is_some_and(|e| only_circles(e, radius) || points_at_circle(e, radius, &old))
        {
            host::run(
                "drawing.dimension.edit",
                json!({ "dimension": id, "set": { "diameter": true } }),
            )?;
            changed.push((*id).to_string());
        }
    }
    Ok(changed)
}

/// Строка «N отв.» под числом.
pub(super) fn is_count(line: &str) -> bool {
    line.strip_suffix(" отв.")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Убирает из текста размера прежнее «N отв. » перед числом.
pub(super) fn without_count(line: &str) -> &str {
    match line.split_once(" отв. ") {
        Some((n, rest)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => line,
    }
}

/// Номера элементов модели, чьи боковые грани сходятся на ребре: «F1:bottom|F4:bore:side:0» → 4.
fn sides(edge: &str) -> impl Iterator<Item = u64> + '_ {
    edge.split('|')
        .filter(|face| face.contains(":bore") || face.contains(":side"))
        .filter_map(|face| face.strip_prefix('F')?.split(':').next()?.parse().ok())
}

fn vector(value: &Value) -> Option<[f64; 3]> {
    Some([value[0].as_f64()?, value[1].as_f64()?, value[2].as_f64()?])
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Одинаковые отверстия на одной поверхности, к которым относится размер: их ключ и количество.
fn group(holes: &Value, dimension: &Value) -> Option<(String, usize)> {
    let edge = &dimension["record"]["kind"]["radial"]["edge"];
    if edge["path"].as_array().is_some_and(|p| !p.is_empty()) {
        return None;
    }
    let (body, name) = (edge["body"].as_str()?, edge["name"].as_str()?);
    let diameter = dimension["value"].as_f64()?;
    let all = holes["holes"].as_array()?;
    let sources: Vec<u64> = sides(name).collect();
    let seed = all.iter().position(|h| {
        h["body"] == body
            && h["diameter"]
                .as_f64()
                .is_some_and(|d| (d - diameter).abs() < SAME)
            && h["source_feature"]["id"]
                .as_u64()
                .is_some_and(|id| sources.contains(&id))
    })?;
    let (number, members) = holes["groups"]
        .as_array()?
        .iter()
        .map(|g| g["holes"].as_array().cloned().unwrap_or_default())
        .enumerate()
        .find(|(_, members)| members.iter().any(|i| i.as_u64() == Some(seed as u64)))?;
    let axis = vector(&all[seed]["axis"])?;
    let level = dot(vector(&all[seed]["center"])?, axis);
    let count = members
        .iter()
        .filter_map(|i| all.get(usize::try_from(i.as_u64()?).ok()?))
        .filter(|h| {
            h["body"] == body
                && vector(&h["axis"]).is_some_and(|a| dot(a, axis) > 1.0 - 1e-6)
                && vector(&h["center"]).is_some_and(|c| (dot(c, axis) - level).abs() < SAME)
        })
        .count();
    Some((format!("{body} {number} {level:.3}"), count))
}

/// Повторяет ли размер то, что уже названо подписью отверстия на том же виде (ГОСТ 2.307-2011,
/// п. 4.2: размеры не повторяют).
fn in_label(labels: &[Labelled], dimension: &Value) -> bool {
    let record = &dimension["record"];
    let edge = &record["kind"]["radial"]["edge"];
    let (Some(name), Some(value)) = (edge["name"].as_str(), dimension["value"].as_f64()) else {
        return false;
    };
    let own = edge["path"].as_array().is_none_or(|p| p.is_empty());
    own && labels.iter().any(|label| {
        label.view == record["view"]
            && label.body == edge["body"]
            && label.diameters.iter().any(|d| (d - value).abs() < SAME)
            && features(name).any(|id| id == label.feature)
    })
}

/// Номера всех элементов модели в имени ребра.
fn features(edge: &str) -> impl Iterator<Item = u64> + '_ {
    edge.split('|')
        .filter_map(|face| face.strip_prefix('F')?.split(':').next()?.parse().ok())
}

/// Середина рамки числа на листе.
fn middle(dimension: &Value) -> [f64; 2] {
    let corners = dimension["layout"]["text_boxes"][0].as_array();
    let mut sum = [0.0, 0.0];
    let mut count = 0.0;
    for corner in corners.into_iter().flatten() {
        if let (Some(x), Some(y)) = (corner[0].as_f64(), corner[1].as_f64()) {
            sum = [sum[0] + x, sum[1] + y];
            count += 1.0;
        }
    }
    [sum[0] / f64::max(count, 1.0), sum[1] / f64::max(count, 1.0)]
}

/// Размер отверстия из группы: номер, свой ли у него текст, количество, середина числа.
type Member<'a> = (&'a str, bool, usize, [f64; 2]);

/// Что сделано с размерами окружностей.
#[derive(Default)]
pub(super) struct Prepared {
    /// Размеры, где радиус стал диаметром.
    pub diameters: Vec<String>,
    /// Убрано повторных размеров.
    pub removed: usize,
    /// Для размера отверстия: сколько таких отверстий написать перед числом.
    pub counts: BTreeMap<String, usize>,
}

/// Готовит размеры `ids`. Повторные убираются только при `tidy`, то есть когда ничего не выделено.
pub(super) fn prepare(drawing: &str, ids: &[&str], tidy: bool) -> Result<Prepared, PluginError> {
    let mut prepared = Prepared {
        diameters: to_diameters(ids)?,
        ..Prepared::default()
    };
    // Без модели с отверстиями количество не пишется.
    let Ok(holes) = host::run("inspect.holes", json!({})) else {
        return Ok(prepared);
    };
    // Размеры одного вида об одних и тех же отверстиях: номер, свой ли у него текст, количество,
    // середина числа.
    let mut same: BTreeMap<String, Vec<Member>> = BTreeMap::new();
    let labels = if tidy { holes::labelled()? } else { Vec::new() };
    let mut extra: Vec<&str> = Vec::new();
    // Где стоят числа всех диаметров: вид и середина.
    let mut texts: Vec<(&str, String, [f64; 2])> = Vec::new();
    for id in ids {
        let dimension = host::run("drawing.dimension.inspect", json!({ "dimension": id }))?;
        let record = &dimension["record"];
        // SolidCraft до 0.72 пишет знак диаметра как «Ø», с 0.73 как «⌀».
        if !dimension["text"]
            .as_str()
            .is_some_and(|t| t.contains(['Ø', '⌀']))
        {
            continue;
        }
        let own = record["override_text"].as_str().is_some_and(|text| {
            let lines: Vec<&str> = text
                .lines()
                .filter(|l| !l.trim().is_empty() && !is_count(l))
                .collect();
            !matches!(lines.as_slice(), [line] if without_count(line) == "{value}")
        });
        let own = own || !record["tolerance"].is_null();
        if !own && in_label(&labels, &dimension) {
            extra.push(id);
            continue;
        }
        let view = record["view"].to_string();
        let at = middle(&dimension);
        texts.push((id, view.clone(), at));
        if let Some((key, count)) = group(&holes, &dimension) {
            same.entry(format!("{view} {key}"))
                .or_default()
                .push((id, own, count, at));
        }
    }
    for (key, mut members) in same {
        // Насколько число размера далеко от чисел других окружностей того же вида.
        let room = |at: [f64; 2]| {
            texts
                .iter()
                .filter(|(id, view, _)| {
                    key.starts_with(view.as_str()) && !members.iter().any(|m| m.0 == *id)
                })
                .map(|(.., other)| (at[0] - other[0]).hypot(at[1] - other[1]))
                .fold(f64::INFINITY, f64::min)
        };
        let mut ranked: Vec<_> = members.iter().map(|m| (*m, room(m.3))).collect();
        // Число остаётся у размера со своим текстом или допуском, если такой есть, иначе у того,
        // где вокруг свободнее.
        ranked.sort_by(|a, b| b.0.1.cmp(&a.0.1).then(b.1.total_cmp(&a.1)));
        members = ranked.into_iter().map(|(m, _)| m).collect();
        let Some(&(keep, _, count, _)) = members.first() else {
            continue;
        };
        if count > 1 && (tidy || members.len() == 1) {
            prepared.counts.insert(keep.to_string(), count);
        }
        if tidy {
            extra.extend(members.iter().skip(1).filter(|m| !m.1).map(|m| m.0));
        }
    }
    if !extra.is_empty() {
        let items: Vec<Value> = extra
            .iter()
            .map(|id| json!({ "type": "drawing", "drawing": drawing, "object": id }))
            .collect();
        host::run("selection.delete", json!({ "items": items }))?;
        prepared.removed = extra.len();
    }
    Ok(prepared)
}
