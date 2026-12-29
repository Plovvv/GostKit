//! «Шероховатость»: знак по ГОСТ 2.309-73 на поверхности или общий в правом верхнем углу листа.
//!
//! Знак это значок SolidCraft. Он встаёт на вид, где выбранная в модели грань видна ребром.

use super::FONT;
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::roughness::{self, CORNER, LEADER, ON_VIEW, Piece, Roughness, Sign, Size};
use serde_json::{Value, json};

const NAME: &str = "gostkit-rough ";
const COMMON: &str = "gostkit-rough-common ";
/// Поле рамки сверху и справа и отступ углового знака от неё, мм (черт. 12: 5…10).
const FRAME: f64 = 5.0;
const INSET: f64 = 7.0;

type Point = [f64; 3];

fn point(value: &Value) -> Option<Point> {
    Some([value[0].as_f64()?, value[1].as_f64()?, value[2].as_f64()?])
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Point, k: f64) -> Point {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn say(message: &str) -> Value {
    host::say(message);
    json!({ "message": message })
}

fn read(params: &Value) -> Roughness {
    let text = |name: &str| params[name].as_str().unwrap_or("").trim().to_string();
    Roughness {
        sign: match params["sign"].as_str() {
            Some("removal") => Sign::Removal,
            Some("no_removal") => Sign::NoRemoval,
            _ => Sign::Any,
        },
        // «Своё значение…» в списке: берётся то, что набрано в поле под ним.
        value: match text("value").as_str() {
            "own" => text("custom"),
            _ => text("value"),
        },
        process: text("process"),
        rest: params["place"] == "common" && params["rest"] == true,
    }
}

/// Ширина строки, набранной чертёжным шрифтом: пробная заметка, которую тут же убирают.
fn width(text: &str, cap: f64, sheet: &Value) -> Result<f64, PluginError> {
    if text.is_empty() {
        return Ok(0.0);
    }
    let note = host::run(
        "drawing.note.add",
        json!({ "anchor": { "sheet": sheet }, "at": [50.0, 50.0],
            "content": [{ "text": text }], "cap_mm": cap }),
    )?;
    let id = note["note"].clone();
    let info = host::run("drawing.note.inspect", json!({ "note": id }))?;
    host::run("drawing.note.delete", json!({ "note": id }))?;
    let x = info["layout"]["text_box"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|corner| corner[0].as_f64());
    let left = x.clone().fold(f64::INFINITY, f64::min);
    let right = x.fold(f64::NEG_INFINITY, f64::max);
    // Без шрифта SolidCraft не раскладывает текст: тогда оценка по числу букв.
    Ok(if right > left {
        right - left
    } else {
        text.chars().count() as f64 * cap * 0.7
    })
}

fn json_pieces(pieces: &[Piece]) -> Value {
    let line = |a: &[f64; 2], b: &[f64; 2]| json!({ "type": "line", "a": a, "b": b });
    let stroke = |path: Value, thick: bool| {
        let weight = if thick { "visible" } else { "thin" };
        json!({ "stroke": { "path": [path], "line": weight } })
    };
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Line(a, b, thick) => stroke(line(a, b), *thick),
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
                thick,
            } => stroke(
                json!({ "type": "arc", "center": center, "radius": radius,
                    "start": start, "sweep": sweep }),
                *thick,
            ),
            // SolidCraft ставит строку серединой на `at`, а не базовой линией.
            Piece::Text { at, text, cap } => json!({ "text": {
                "at": [at[0], at[1] + cap / 2.0], "content": [{ "text": text }], "cap_mm": cap,
            } }),
            Piece::Fill([a, b, c]) => {
                json!({ "fill": { "path": [line(a, b), line(b, c), line(c, a)] } })
            }
        })
        .collect()
}

/// Заводит значок на открытом чертеже и ставит его.
fn put(
    name: &str,
    pieces: &[Piece],
    anchor: Value,
    at: [f64; 2],
    angle: f64,
) -> Result<(), PluginError> {
    let symbol = host::run(
        "drawing.symbol.define",
        json!({ "name": name, "pieces": json_pieces(pieces) }),
    )?;
    host::run(
        "drawing.symbol.place",
        json!({ "symbol": symbol["symbol"], "anchor": anchor, "at": at, "angle": angle }),
    )?;
    Ok(())
}

/// Свободное имя значка: номер на единицу больше наибольшего.
fn free_name(prefix: &str, inspected: &Value) -> String {
    let last = inspected["symbols"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            s["name"]
                .as_str()?
                .strip_prefix(prefix)?
                .split(' ')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", last.saturating_add(1))
}

fn drawings() -> Result<Vec<Value>, PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    Ok(list["drawings"].as_array().cloned().unwrap_or_default())
}

/// Открывает нужный чертёж (открытый, иначе первый) и ставит в нём шрифт GostKit.
fn open_drawing(drawings: &[Value]) -> Result<Option<Value>, PluginError> {
    let Some(drawing) = drawings
        .iter()
        .find(|d| d["open"] == true)
        .or_else(|| drawings.first())
    else {
        return Ok(None);
    };
    super::mass::open(&drawing["id"])?;
    Ok(Some(font()?))
}

/// Свой выбор шрифта не трогается, заменяется только встроенный.
fn font() -> Result<Value, PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    if inspected["font"] == "" {
        host::run("drawing.set", json!({ "font": FONT }))?;
    }
    Ok(inspected)
}

fn sizes(roughness: &Roughness, size: Size, sheet: &Value) -> Result<(f64, f64), PluginError> {
    Ok((
        width(&roughness.value, size.h, sheet)?,
        width(&roughness.process, size.h, sheet)?,
    ))
}

/// Общий знак: правый верхний угол первого листа, прежний заменяется.
fn common(roughness: &Roughness) -> Result<Value, PluginError> {
    let Some(drawing) = open_drawing(&drawings()?)? else {
        return Ok(say("Сначала создайте чертёж."));
    };
    let first = &drawing["sheets"][0];
    let (Some(width_mm), Some(height_mm)) =
        (first["size_mm"][0].as_f64(), first["size_mm"][1].as_f64())
    else {
        return Ok(say("Не удалось узнать размер листа."));
    };
    for symbol in drawing["symbols"].as_array().into_iter().flatten() {
        if symbol["name"]
            .as_str()
            .is_some_and(|n| n.starts_with(COMMON))
        {
            host::run(
                "drawing.symbol.delete",
                json!({ "symbol": symbol["id"], "placements": "delete" }),
            )?;
        }
    }
    let (value, process) = sizes(roughness, CORNER, &first["id"])?;
    let pieces = roughness::mark(roughness, CORNER, value, process);
    let [right, up] = roughness::extent(&pieces, value.max(process));
    let at = corner([width_mm, height_mm], [right, up]);
    put(
        &common_name([right, up]),
        &pieces,
        json!({ "sheet": first["id"] }),
        at,
        0.0,
    )?;
    Ok(say(
        "Общая шероховатость поставлена в правый верхний угол первого листа.",
    ))
}

/// Место углового знака на листе по его вылету вправо и вверх от острия.
fn corner(sheet: [f64; 2], reach: [f64; 2]) -> [f64; 2] {
    let mut at = [0, 1].map(|i| sheet[i] - FRAME - INSET - reach[i]);
    // У книжных листов больше A4 в правом верхнем углу стоит вертикальная графа 26: знак левее.
    if sheet[1] > sheet[0] && sheet[0] > 210.5 {
        at[0] -= gost_core::title_block::GRAPH_26.1;
    }
    at
}

/// Имя углового знака хранит его вылет вправо и вверх: `drawing.inspect` линий значка не отдаёт,
/// а после смены формата знак надо поставить на то же расстояние от угла.
fn common_name(reach: [f64; 2]) -> String {
    format!("{COMMON}{:.3} {:.3}", reach[0], reach[1])
}

fn common_reach(name: &str) -> Option<[f64; 2]> {
    let (right, up) = name.strip_prefix(COMMON)?.split_once(' ')?;
    Some([right.parse().ok()?, up.parse().ok()?])
}

/// После смены формата возвращает общий знак листа в правый верхний угол. `drawing` это ответ
/// `drawing.inspect`, `size` новые ширина и высота листа.
pub fn refit_common(drawing: &Value, sheet: &Value, size: [f64; 2]) -> Result<(), PluginError> {
    for symbol in drawing["symbols"].as_array().into_iter().flatten() {
        let Some(reach) = symbol["name"].as_str().and_then(common_reach) else {
            continue;
        };
        for placed in drawing["placed_symbols"].as_array().into_iter().flatten() {
            if placed["symbol"] != symbol["id"] || placed["anchor"]["sheet"] != *sheet {
                continue;
            }
            host::run(
                "drawing.symbol.placed.delete",
                json!({ "placement": placed["id"] }),
            )?;
            host::run(
                "drawing.symbol.place",
                json!({ "symbol": symbol["id"], "anchor": { "sheet": sheet },
                    "at": corner(size, reach) }),
            )?;
        }
    }
    Ok(())
}

/// Цилиндр или конус: ось и радиус `base + slope * t` на расстоянии `t` от начала вдоль оси.
struct Round {
    origin: Point,
    axis: Point,
    base: f64,
    slope: f64,
    /// Радиус окружности, видной с торца: у конуса это большая кромка.
    rim: f64,
}

impl Round {
    fn radius(&self, t: f64) -> f64 {
        self.base + self.slope * t
    }

    /// Расстояние вдоль оси и единичное направление от оси к точке. На самой оси направления нет.
    fn split(&self, p: Point) -> Option<(f64, Point)> {
        let from = sub(p, self.origin);
        let t = dot(from, self.axis);
        let out = sub(from, scale(self.axis, t));
        let length = dot(out, out).sqrt();
        (length > 1e-9).then(|| (t, scale(out, 1.0 / length)))
    }

    /// Точка на расстоянии `t` вдоль оси, отступив от поверхности на `off` наружу.
    fn at(&self, t: f64, out: Point, off: f64) -> Point {
        let up = scale(self.axis, t);
        add(add(self.origin, up), scale(out, self.radius(t) + off))
    }
}

/// Конус по ответу SolidCraft. Большой радиус выводится из площади и периметра усечённого
/// конуса: сумма радиусов это периметр / 2π, образующая это площадь / (π × сумма).
fn cone(item: &Value) -> Option<Round> {
    let surface = &item["surface"];
    let slope = surface["half_angle_deg"].as_f64()?.to_radians();
    let ring = item["perimeter_mm"].as_f64()?;
    let slant = 2.0 * item["area_mm2"].as_f64()? / ring;
    let rim = ring / (4.0 * std::f64::consts::PI) + slant * slope.sin() / 2.0;
    Some(Round {
        origin: point(&surface["apex"])?,
        axis: point(&surface["axis"])?,
        base: 0.0,
        slope: slope.tan(),
        rim,
    })
}

struct Face {
    body: String,
    /// Где щёлкнули.
    point: Point,
    /// Нормаль плоскости.
    normal: Option<Point>,
    round: Option<Round>,
}

fn selected() -> Result<Option<Face>, PluginError> {
    let selection = host::run("selection.get", json!({}))?;
    Ok(selection["items"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|item| {
            let surface = &item["surface"];
            // Без места щелчка знак мог бы встать мимо грани.
            let picked = point(&item["point"])?;
            let (normal, round) = match surface["type"].as_str()? {
                "plane" => (Some(point(&surface["normal"])?), None),
                "cylinder" => {
                    let radius = surface["radius"].as_f64()?;
                    let round = Round {
                        origin: point(&surface["origin"])?,
                        axis: point(&surface["axis"])?,
                        base: radius,
                        slope: 0.0,
                        rim: radius,
                    };
                    (None, Some(round))
                }
                "cone" => (None, Some(cone(item)?)),
                _ => return None,
            };
            Some(Face {
                body: item["body"].as_str()?.to_string(),
                point: picked,
                normal,
                round,
            })
        }))
}

/// Отступ пробной точки от поверхности, шаг и длина луча к зрителю, мм.
const NUDGE: f64 = 0.05;
const STEP: f64 = 0.5;
const REACH: f64 = 600.0;

/// Для каждой точки: внутри ли она материала тела.
fn inside(body: &str, points: &[Point]) -> Result<Vec<bool>, PluginError> {
    let reply = host::run(
        "inspect.classify_points",
        json!({ "body": body, "points": points }),
    )?;
    Ok(reply["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| r["class"] == "inside")
        .collect())
}

/// Отверстие или наружная поверхность: у отверстия под поверхностью в сторону оси пустота.
fn is_hole(face: &Face) -> Result<bool, PluginError> {
    let Some(round) = &face.round else {
        return Ok(false);
    };
    let Some((t, out)) = round.split(face.point) else {
        return Ok(false);
    };
    Ok(inside(&face.body, &[round.at(t, out, -NUDGE)])? == [false])
}

/// Видна ли окружность отверстия с этой стороны: от поверхности к зрителю нет материала.
/// `look` это направление взгляда вида.
fn open_to(face: &Face, look: Point, hole: bool) -> Result<bool, PluginError> {
    let Some(round) = &face.round else {
        return Ok(false);
    };
    let Some((t, out)) = round.split(face.point) else {
        return Ok(false);
    };
    let start = round.at(t, out, if hole { -NUDGE } else { NUDGE });
    let steps = (REACH / STEP) as u32;
    let ray: Vec<Point> = (0..steps)
        .map(|i| sub(start, scale(look, f64::from(i) * STEP)))
        .collect();
    // SolidCraft берёт не больше 256 точек за раз.
    for part in ray.chunks(256) {
        let solid = inside(&face.body, part)?;
        if solid.is_empty() || solid.contains(&true) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Масштаб вида из записи `2:1`.
fn ratio(text: &str) -> Option<f64> {
    let (up, down) = text.split_once(':')?;
    let value = up.trim().parse::<f64>().ok()? / down.trim().parse::<f64>().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

/// Место знака на виде: от середины вида, мм, и поворот в градусах (0: поверхность смотрит вверх).
fn on_view(face: &Face, info: &Value, end: bool) -> Option<([f64; 2], f64)> {
    let direction = &info["direction"];
    let (d, x, y, origin) = (
        point(&direction["direction"])?,
        point(&direction["x"])?,
        point(&direction["y"])?,
        point(&direction["origin"])?,
    );
    let flat = |v: Point| [dot(v, x), dot(v, y)];
    let from = |p: Point| flat([p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]]);
    let extents = &info["extents"];
    let middle = |i: usize| Some((extents["min"][i].as_f64()? + extents["max"][i].as_f64()?) / 2.0);
    let middle = [middle(0)?, middle(1)?];
    let scale = ratio(info["settings"]["scale"]["value"].as_str()?)?;
    let (spot, normal) = match (&face.round, face.normal) {
        (None, Some(normal)) if !end => {
            if dot(normal, d).abs() > 0.01 {
                return None;
            }
            (from(face.point), flat(normal))
        }
        // С торца: выноска к окружности в ту сторону, где щёлкнули.
        (Some(round), _) if end => {
            if dot(round.axis, d).abs() < 0.999 {
                return None;
            }
            let (_, out) = round.split(face.point)?;
            let out = flat(out);
            let center = from(round.origin);
            let spot = [
                center[0] + out[0] * round.rim,
                center[1] + out[1] * round.rim,
            ];
            (spot, out)
        }
        (Some(round), _) => {
            if dot(round.axis, d).abs() > 0.01 {
                return None;
            }
            let along = flat(round.axis);
            let center = from(round.origin);
            let picked = from(face.point);
            let offset = [picked[0] - center[0], picked[1] - center[1]];
            let mut across = [-along[1], along[0]];
            // Та образующая, по которой щёлкнули; посередине берётся верхняя или левая.
            let mut side = offset[0] * across[0] + offset[1] * across[1];
            if side.abs() < 1e-6 {
                side = across[1] - across[0];
            }
            if side < 0.0 {
                across = [-across[0], -across[1]];
            }
            let t = offset[0] * along[0] + offset[1] * along[1];
            let radius = round.radius(t);
            let spot = [
                center[0] + along[0] * t + across[0] * radius,
                center[1] + along[1] * t + across[1] * radius,
            ];
            // У конуса нормаль наклонена к оси.
            let normal = [
                across[0] - along[0] * round.slope,
                across[1] - along[1] * round.slope,
            ];
            (spot, normal)
        }
        _ => return None,
    };
    let turned = info["rotation"].as_f64().unwrap_or(0.0).to_radians();
    let (sin, cos) = turned.sin_cos();
    let rotate = |v: [f64; 2]| [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos];
    let spot = rotate([(spot[0] - middle[0]) * scale, (spot[1] - middle[1]) * scale]);
    let normal = rotate(normal);
    Some((spot, normal[1].atan2(normal[0]).to_degrees() - 90.0))
}

/// Прямоугольник на листе: `[x0, y0, x1, y1]`.
type Area = [f64; 4];

/// Зазор вокруг знака и самая длинная выноска, мм.
const GAP: f64 = 1.0;
const LONGEST: f64 = 150.0;
/// Основная надпись: ширина и высота, мм (ГОСТ 2.104).
const TITLE: [f64; 2] = [185.0, 55.0];

fn shift(a: Area, by: [f64; 2]) -> Area {
    [a[0] + by[0], a[1] + by[1], a[2] + by[0], a[3] + by[1]]
}

fn crosses(a: Area, b: Area) -> bool {
    a[0] < b[2] + GAP && b[0] < a[2] + GAP && a[1] < b[3] + GAP && b[1] < a[3] + GAP
}

fn area(bounds: &Value) -> Option<Area> {
    Some([
        bounds["min"][0].as_f64()?,
        bounds["min"][1].as_f64()?,
        bounds["max"][0].as_f64()?,
        bounds["max"][1].as_f64()?,
    ])
}

/// Отрезок на листе.
type Segment = [[f64; 2]; 2];

/// Сколько чужих оформлений читать: у плагина 256 обращений к программе на команду.
const READ_LIMIT: usize = 150;

/// Что уже нарисовано на листе: прямоугольники видов и надписей, линии размеров и выносок,
/// отдельно надписи, через которые нельзя вести и саму выноску (ГОСТ 2.307, п. 5.31).
#[derive(Default)]
struct Busy {
    boxes: Vec<Area>,
    lines: Vec<Segment>,
    texts: Vec<Area>,
    read: usize,
}

impl Busy {
    /// Свободно ли место: `used` занимают полка и знак, `leader` идёт от стрелки до полки.
    fn free(&self, used: Area, leader: Segment) -> bool {
        !self.boxes.iter().any(|b| crosses(used, *b))
            && !self.lines.iter().any(|l| cuts(*l, grow(used, GAP)))
            && !self.texts.iter().any(|t| cuts(leader, *t))
    }

    /// Разбирает `layout` размера, заметки или позиции: координаты в нём листовые.
    fn add(&mut self, layout: &Value) {
        for key in ["text_boxes", "text_box"] {
            let found = &layout[key];
            let list = match found[0][0].is_array() {
                true => found.as_array().cloned().unwrap_or_default(),
                false => vec![found.clone()],
            };
            for corners in list {
                if let Some(a) = around(&corners) {
                    self.boxes.push(a);
                    self.texts.push(a);
                }
            }
        }
        for key in ["dimension_lines", "extension_lines", "leaders", "lines"] {
            for line in layout[key].as_array().into_iter().flatten() {
                let points: Vec<_> = line
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(xy)
                    .collect();
                self.lines.extend(points.windows(2).map(|w| [w[0], w[1]]));
            }
        }
        if let Some(a) = around(&layout["circle"]) {
            self.boxes.push(a);
        }
    }

    fn annotations(&mut self, ids: &Value, command: &str, key: &str) -> Result<(), PluginError> {
        for id in ids.as_array().into_iter().flatten() {
            if self.read == READ_LIMIT {
                break;
            }
            self.read += 1;
            let mut params = serde_json::Map::new();
            params.insert(key.to_string(), id.clone());
            let info = host::run(command, Value::Object(params))?;
            self.add(&info["layout"]);
        }
        Ok(())
    }
}

/// Прямоугольник вокруг точек.
fn around(points: &Value) -> Option<Area> {
    let points = points.as_array()?.iter().filter_map(xy);
    let a = points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, [x, y]| {
        [a[0].min(x), a[1].min(y), a[2].max(x), a[3].max(y)]
    });
    (a[0] <= a[2]).then_some(a)
}

fn grow(a: Area, by: f64) -> Area {
    [a[0] - by, a[1] - by, a[2] + by, a[3] + by]
}

/// Задевает ли отрезок прямоугольник (отсечение Лянга-Барски).
fn cuts([from, to]: Segment, a: Area) -> bool {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for axis in [0, 1] {
        let (start, step) = (from[axis], to[axis] - from[axis]);
        if step.abs() < 1e-9 {
            if start <= a[axis] || start >= a[axis + 2] {
                return false;
            }
            continue;
        }
        let (one, two) = ((a[axis] - start) / step, (a[axis + 2] - start) / step);
        enter = enter.max(one.min(two));
        leave = leave.min(one.max(two));
    }
    enter < leave
}

/// Куда вывести полку от окружности: кратчайшая выноска, при которой знак лежит внутри рамки и
/// ни на что не налезает. Сначала пробуется сторона, где щёлкнули. Возвращает остриё стрелки от
/// середины вида, поворот и длину.
fn free_leader(
    center: [f64; 2],
    radius: f64,
    preferred: f64,
    view: [f64; 2],
    frame: Area,
    busy: &Busy,
    occupies: impl Fn(f64, f64) -> Area,
) -> Option<([f64; 2], f64, f64)> {
    let angles = [
        preferred, 60.0, 120.0, 240.0, 300.0, 30.0, 150.0, 210.0, 330.0,
    ];
    let mut best: Option<([f64; 2], f64, f64)> = None;
    for angle in angles {
        let (sin, cos) = angle.to_radians().sin_cos();
        let tip = [center[0] + cos * radius, center[1] + sin * radius];
        let turn = angle - 90.0;
        let mut length = LEADER;
        while length <= LONGEST && best.is_none_or(|(_, _, other)| length < other) {
            let a = shift(occupies(turn, length), [view[0] + tip[0], view[1] + tip[1]]);
            let inside = a[0] >= frame[0] && a[1] >= frame[1] && a[2] <= frame[2];
            let knee = [tip[0] + cos * length, tip[1] + sin * length];
            let leader = [tip, knee].map(|p| [view[0] + p[0], view[1] + p[1]]);
            if inside && a[3] <= frame[3] && busy.free(a, leader) {
                best = Some((tip, turn, length));
            }
            length += 2.0;
        }
    }
    best
}

/// Занятые места листа: виды, основная надпись, размеры, заметки, позиции и уже поставленные
/// выноски шероховатости.
fn taken(inspected: &Value, sheet: &Value, frame: Area) -> Result<Busy, PluginError> {
    let mut busy = Busy::default();
    busy.boxes
        .push([frame[2] - TITLE[0], frame[1], frame[2], frame[1] + TITLE[1]]);
    busy.annotations(&sheet["notes"], "drawing.note.inspect", "note")?;
    for view in sheet["views"].as_array().into_iter().flatten() {
        let info = host::run("drawing.view.inspect", json!({ "view": view["id"] }))?;
        busy.boxes.extend(area(&info["boundary_mm"]));
        busy.annotations(
            &view["dimensions"],
            "drawing.dimension.inspect",
            "dimension",
        )?;
        busy.annotations(&view["notes"], "drawing.note.inspect", "note")?;
        busy.annotations(&view["balloons"], "drawing.balloon.inspect", "balloon")?;
        let Some(middle) = middle(&info) else {
            continue;
        };
        for placed in inspected["placed_symbols"].as_array().into_iter().flatten() {
            if placed["anchor"]["view"] != view["id"] {
                continue;
            }
            let found = inspected["symbols"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["id"] == placed["symbol"])
                .and_then(|s| kept_box(s["name"].as_str()?));
            busy.boxes.extend(found.map(|a| shift(a, middle)));
        }
    }
    Ok(busy)
}

/// Середина вида на листе. У проекционного вида `place` точки не называет, поэтому берётся
/// середина его рамки.
fn middle(info: &Value) -> Option<[f64; 2]> {
    let [x0, y0, x1, y1] = area(&info["boundary_mm"])?;
    Some([(x0 + x1) / 2.0, (y0 + y1) / 2.0])
}

fn xy(value: &Value) -> Option<[f64; 2]> {
    Some([value[0].as_f64()?, value[1].as_f64()?])
}

/// Имя выноски хранит занятое ею место от середины вида: линий значка SolidCraft не отдаёт.
fn kept_box(name: &str) -> Option<Area> {
    let mut parts = name.strip_prefix(NAME)?.split(' ').skip(1);
    let mut next = || parts.next()?.parse::<f64>().ok();
    Some([next()?, next()?, next()?, next()?])
}

/// Где стоит знак: чертёж, лист и вид.
struct Target<'a> {
    inspected: &'a Value,
    sheet: &'a Value,
    view: &'a Value,
    info: &'a Value,
}

/// Ставит знак так, как позволяет поворот: прямо на поверхность или на полке выноски.
fn stand(
    roughness: &Roughness,
    target: &Target,
    mut at: [f64; 2],
    mut turn: f64,
    rim: Option<f64>,
) -> Result<(), PluginError> {
    let sheet = &target.sheet["id"];
    let (value, process) = sizes(roughness, ON_VIEW, sheet)?;
    let mut name = free_name(NAME, target.inspected);
    let anchor = json!({ "view": target.view["id"] });
    if rim.is_none() && roughness::fits_directly(turn) {
        let pieces = roughness::mark(roughness, ON_VIEW, value, process);
        return put(&name, &pieces, anchor, at, turn);
    }
    let mut length = LEADER;
    let size = xy(&target.sheet["size_mm"]);
    let middle = middle(target.info);
    if let (Some(radius), Some(size), Some(middle)) = (rim, size, middle) {
        // Поле рамки слева 20 мм, с остальных сторон по 5 (ГОСТ 2.104).
        let frame = [20.0, FRAME, size[0] - FRAME, size[1] - FRAME];
        let (sin, cos) = (turn + 90.0).to_radians().sin_cos();
        let center = [at[0] - cos * radius, at[1] - sin * radius];
        let busy = taken(target.inspected, target.sheet, frame)?;
        let occupies = |t, l| roughness::leader_box(roughness, t, l, value, process);
        if let Some(free) = free_leader(center, radius, turn + 90.0, middle, frame, &busy, occupies)
        {
            (at, turn, length) = free;
        }
    }
    let used = shift(
        roughness::leader_box(roughness, turn, length, value, process),
        at,
    );
    name = format!(
        "{name} {:.1} {:.1} {:.1} {:.1}",
        used[0], used[1], used[2], used[3]
    );
    let pieces = roughness::on_leader(roughness, turn, length, value, process);
    put(&name, &pieces, anchor, at, 0.0)
}

pub const NO_FACE: &str = "Сначала выберите грань: слева сверху «Дизайн», щёлкните по грани и \
    нажмите «Шероховатость поверхности» ещё раз.";

pub fn has_face() -> Result<bool, PluginError> {
    Ok(selected()?.is_some())
}

/// Знак на поверхности ставится только по выбранной грани: без неё он повис бы в воздухе.
fn surface(roughness: &Roughness) -> Result<Value, PluginError> {
    let Some(face) = selected()? else {
        return Ok(say(NO_FACE));
    };
    let hole = is_hole(&face)?;
    let drawings = drawings()?;
    // Сначала вид, где поверхность видна ребром. Внутренняя поверхность там видна только штрихом
    // (п. 2.2), поэтому отверстие подписывается выноской на виде с торца, где видна окружность.
    let passes: &[bool] = if hole { &[true] } else { &[false, true] };
    for &end in passes {
        for drawing in &drawings {
            super::mass::open(&drawing["id"])?;
            let inspected = host::run("drawing.inspect", json!({}))?;
            for sheet in inspected["sheets"].as_array().into_iter().flatten() {
                for view in sheet["views"].as_array().into_iter().flatten() {
                    if view["kind"] != "base" && view["kind"] != "projected" {
                        continue;
                    }
                    let info = host::run("drawing.view.inspect", json!({ "view": view["id"] }))?;
                    let Some((at, turn)) = on_view(&face, &info, end) else {
                        continue;
                    };
                    let Some(look) = point(&info["direction"]["direction"]) else {
                        continue;
                    };
                    if end && !open_to(&face, look, hole)? {
                        continue;
                    }
                    font()?;
                    // С торца выноска упирается в окружность: её радиус на листе.
                    let rim = face.round.as_ref().filter(|_| end).and_then(|r| {
                        Some(r.rim * ratio(info["settings"]["scale"]["value"].as_str()?)?)
                    });
                    let target = Target {
                        inspected: &inspected,
                        sheet,
                        view,
                        info: &info,
                    };
                    stand(roughness, &target, at, turn, rim)?;
                    return Ok(say("Знак поставлен на выбранную поверхность."));
                }
            }
        }
    }
    Ok(say(if hole {
        "Отверстие видно только штриховой линией. Добавьте на чертёж вид с его торца."
    } else {
        "Нет вида, на котором эта поверхность видна ребром. Добавьте такой вид на чертёж."
    }))
}

pub fn run(params: &Value) -> Result<Value, PluginError> {
    let roughness = read(params);
    let before = drawings()?
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| d["id"].clone());
    let reply = if params["place"] == "common" {
        common(&roughness)?
    } else {
        surface(&roughness)?
    };
    match before {
        Some(id) => super::mass::open(&id)?,
        None => {
            host::run("drawing.close", json!({}))?;
        }
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// После смены формата знак встаёт на то же расстояние от правого верхнего угла.
    #[test]
    fn moved_common_sign_keeps_its_offset() {
        let read = common_reach(&common_name([32.815, 10.5]));
        assert_eq!(read, Some([32.815, 10.5]));
        let a4 = corner([210.0, 297.0], [32.815, 10.5]);
        let a3 = corner([420.0, 297.0], [32.815, 10.5]);
        assert!((a3[0] - a4[0] - 210.0).abs() < 1e-9);
        assert!((a3[1] - a4[1]).abs() < 1e-9);
        assert_eq!(common_reach("gost_title_block"), None);
    }

    /// Зенковка 2 × 45° на отверстии Ø8: числа SolidCraft дают большую кромку Ø12.
    #[test]
    fn cone_rim_comes_from_area_and_ring() {
        let item = json!({
            "area_mm2": 88.857_658_763, "perimeter_mm": 62.831_853_072,
            "surface": { "apex": [12.0, 0.0, 14.0], "axis": [0.0, 0.0, 1.0], "half_angle_deg": 45.0 }
        });
        let cone = cone(&item);
        assert!(
            cone.is_some_and(|c| (c.rim - 6.0).abs() < 1e-6 && (c.radius(5.0) - 5.0).abs() < 1e-9)
        );
    }

    /// С торца выноска упирается в окружность там, куда щёлкнули; сбоку этот вид её не берёт.
    #[test]
    fn hole_from_the_end_takes_the_circle() {
        let face = Face {
            body: "Body1".into(),
            point: [-17.0, 0.0, 10.0],
            normal: None,
            round: Some(Round {
                origin: [-12.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                base: 5.0,
                slope: 0.0,
                rim: 5.0,
            }),
        };
        let info = json!({
            "direction": { "direction": [0.0, 0.0, -1.0], "x": [1.0, 0.0, 0.0],
                "y": [0.0, 1.0, 0.0], "origin": [0.0, 0.0, 0.0] },
            "extents": { "min": [-30.0, -30.0], "max": [30.0, 30.0] },
            "settings": { "scale": { "value": "2:1" } }
        });
        let spot = on_view(&face, &info, true);
        assert!(spot.is_some_and(|(at, turn)| (at[0] + 34.0).abs() < 1e-9
            && at[1].abs() < 1e-9
            && (turn - 90.0).abs() < 1e-9));
        assert!(on_view(&face, &info, false).is_none());
    }

    /// Отверстие у левого края вида: полка уходит за вид, а второй знак не ложится на первый.
    #[test]
    fn leader_finds_free_space() {
        let roughness = read(&json!({ "value": "Ra 3,2" }));
        let occupies = |t, l| roughness::leader_box(&roughness, t, l, 10.0, 0.0);
        let view = [200.0, 150.0];
        let frame = [20.0, 5.0, 415.0, 292.0];
        let outline = [160.0, 110.0, 240.0, 190.0];
        let mut busy = Busy {
            boxes: vec![outline],
            ..Busy::default()
        };
        for center in [[-20.0, 0.0], [-20.0, 0.0]] {
            let found = free_leader(center, 6.0, 180.0, view, frame, &busy, occupies);
            assert!(found.is_some());
            if let Some((tip, turn, length)) = found {
                let used = shift(occupies(turn, length), [view[0] + tip[0], view[1] + tip[1]]);
                assert!(!busy.boxes.iter().any(|t| crosses(used, *t)), "{used:?}");
                busy.boxes.push(used);
            }
        }
    }

    /// Знак не садится на размерную линию и число, выноска не идёт через чужую надпись.
    #[test]
    fn leader_avoids_dimensions_and_notes() {
        let mut busy = Busy::default();
        busy.add(&json!({
            "dimension_lines": [[[100.0, 160.0], [300.0, 160.0]]],
            "text_boxes": [[[190.0, 161.0], [210.0, 161.0], [210.0, 165.0], [190.0, 165.0]]],
        }));
        busy.add(&json!({ "text_box": [[120.0, 130.0], [140.0, 142.0]] }));
        assert_eq!(busy.boxes.len(), 2);
        assert!(!busy.free(
            [150.0, 155.0, 170.0, 165.0],
            [[150.0, 100.0], [150.0, 155.0]]
        ));
        assert!(!busy.free(
            [190.0, 180.0, 210.0, 187.0],
            [[200.0, 150.0], [200.0, 180.0]]
        ));
        // Размерную линию выноска пересечь может.
        assert!(busy.free(
            [150.0, 180.0, 170.0, 187.0],
            [[150.0, 150.0], [150.0, 180.0]]
        ));
    }

    #[test]
    fn leader_name_keeps_its_place() {
        assert_eq!(
            kept_box("gostkit-rough 2 -1.0 2.0 3.0 4.0"),
            Some([-1.0, 2.0, 3.0, 4.0])
        );
        assert_eq!(kept_box("gostkit-rough 2"), None);
    }
}
