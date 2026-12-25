//! «Шероховатость»: знак по ГОСТ 2.309-73 на поверхности или общий в правом верхнем углу листа.
//!
//! Знак это значок SolidCraft. Он встаёт на вид, где выбранная в модели грань видна ребром.

use super::FONT;
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::roughness::{self, CORNER, ON_VIEW, Piece, Roughness, Sign, Size};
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

/// Выбранная грань: плоскость или цилиндр, и место, куда щёлкнули.
struct Face {
    point: Point,
    /// Нормаль плоскости.
    normal: Option<Point>,
    /// Точка на оси, ось и радиус цилиндра.
    cylinder: Option<(Point, Point, f64)>,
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
            match surface["type"].as_str()? {
                "plane" => Some(Face {
                    point: picked,
                    normal: Some(point(&surface["normal"])?),
                    cylinder: None,
                }),
                "cylinder" => {
                    let origin = point(&surface["origin"])?;
                    Some(Face {
                        point: picked,
                        normal: None,
                        cylinder: Some((
                            origin,
                            point(&surface["axis"])?,
                            surface["radius"].as_f64()?,
                        )),
                    })
                }
                _ => None,
            }
        }))
}

/// Масштаб вида из записи `2:1`.
fn ratio(text: &str) -> Option<f64> {
    let (up, down) = text.split_once(':')?;
    let value = up.trim().parse::<f64>().ok()? / down.trim().parse::<f64>().ok()?;
    (value.is_finite() && value > 0.0).then_some(value)
}

/// Место знака на виде: от середины вида, мм, и поворот в градусах (0: поверхность смотрит вверх).
fn on_view(face: &Face, info: &Value) -> Option<([f64; 2], f64)> {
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
    let (spot, normal) = if let Some(normal) = face.normal {
        if dot(normal, d).abs() > 0.01 {
            return None;
        }
        (from(face.point), flat(normal))
    } else {
        let (center, axis, radius) = face.cylinder?;
        if dot(axis, d).abs() > 0.01 {
            return None;
        }
        let along = flat(axis);
        let center = from(center);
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
        let spot = [
            center[0] + along[0] * t + across[0] * radius,
            center[1] + along[1] * t + across[1] * radius,
        ];
        (spot, across)
    };
    let turned = info["rotation"].as_f64().unwrap_or(0.0).to_radians();
    let (sin, cos) = turned.sin_cos();
    let rotate = |v: [f64; 2]| [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos];
    let spot = rotate([(spot[0] - middle[0]) * scale, (spot[1] - middle[1]) * scale]);
    let normal = rotate(normal);
    Some((spot, normal[1].atan2(normal[0]).to_degrees() - 90.0))
}

/// Ставит знак так, как позволяет поворот: прямо на поверхность или на полке выноски.
fn stand(
    roughness: &Roughness,
    sheet: &Value,
    anchor: Value,
    at: [f64; 2],
    turn: f64,
) -> Result<(), PluginError> {
    let (value, process) = sizes(roughness, ON_VIEW, sheet)?;
    let inspected = host::run("drawing.inspect", json!({}))?;
    let name = free_name(NAME, &inspected);
    if roughness::fits_directly(turn) {
        let pieces = roughness::mark(roughness, ON_VIEW, value, process);
        put(&name, &pieces, anchor, at, turn)
    } else {
        let pieces = roughness::on_leader(roughness, turn, value, process);
        put(&name, &pieces, anchor, at, 0.0)
    }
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
    let drawings = drawings()?;
    for drawing in &drawings {
        super::mass::open(&drawing["id"])?;
        let inspected = host::run("drawing.inspect", json!({}))?;
        for sheet in inspected["sheets"].as_array().into_iter().flatten() {
            for view in sheet["views"].as_array().into_iter().flatten() {
                if view["kind"] != "base" && view["kind"] != "projected" {
                    continue;
                }
                let info = host::run("drawing.view.inspect", json!({ "view": view["id"] }))?;
                let Some((at, turn)) = on_view(&face, &info) else {
                    continue;
                };
                font()?;
                stand(
                    roughness,
                    &sheet["id"],
                    json!({ "view": view["id"] }),
                    at,
                    turn,
                )?;
                return Ok(say("Знак поставлен на выбранную поверхность."));
            }
        }
    }
    Ok(say(
        "Нет вида, на котором эта поверхность видна ребром. Добавьте такой вид на чертёж.",
    ))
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
}
