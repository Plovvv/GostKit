//! «Местный разрез»: по выбранному в модели отверстию чертит разрез прямо на его боковом виде.
//!
//! Местного разреза в SolidCraft 0.75.0 нет, поэтому это значок GostKit поверх вида: контур
//! отверстия, волнистая линия и штриховка одним объектом. Он держится за вид и ходит вместе с
//! ним, но за моделью сам не следит: его переделывает «Оформить по ГОСТ», а повторное нажатие убирает.
//! Значок называется по виду и элементу модели, по этому имени его и находят.

use super::holes;
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::local_section::{self, Bore, Frame};
use serde_json::{Value, json};

const NAME: &str = "gostkit-section ";

type Point = [f64; 3];

fn point(value: &Value) -> Option<Point> {
    Some([value[0].as_f64()?, value[1].as_f64()?, value[2].as_f64()?])
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn say(text: &str) -> Value {
    host::say(text);
    json!({ "message": text })
}

/// Отверстие, названное так, чтобы найти его после правки модели: номер элемента, который его
/// сделал, и номер отверстия среди отверстий этого элемента.
fn key(holes: &[Value], at: usize) -> Option<String> {
    let feature = holes[at]["source_feature"]["id"].as_u64()?;
    let order = holes[..at]
        .iter()
        .filter(|h| h["source_feature"]["id"] == feature)
        .count();
    Some(format!("{feature} {order}"))
}

fn find<'a>(holes: &'a [Value], wanted: &str) -> Option<&'a Value> {
    (0..holes.len())
        .find(|&at| key(holes, at).as_deref() == Some(wanted))
        .map(|at| &holes[at])
}

/// Отверстие, на ось которого указывает выбранное в модели.
fn chosen(holes: &[Value]) -> Result<Option<usize>, PluginError> {
    let Some((on, axis, body)) = holes::selected()? else {
        return Ok(None);
    };
    Ok(holes.iter().position(|hole| {
        let (Some(center), Some(along)) = (point(&hole["center"]), point(&hole["axis"])) else {
            return false;
        };
        let d = [on[0] - center[0], on[1] - center[1], on[2] - center[2]];
        let off = dot(d, d) - dot(d, along).powi(2);
        (body.is_null() || hole["body"] == body)
            && dot(axis, along).abs() > 0.999
            && off.max(0.0).sqrt() < 0.01
    }))
}

/// Боковой вид: на нём ось отверстия лежит в плоскости листа.
struct View {
    id: String,
    scale: f64,
    /// Где на листе начало координат модели.
    origin: [f64; 2],
    min: [f64; 2],
    max: [f64; 2],
    x: Point,
    y: Point,
}

fn view(id: &str, axis: Point) -> Result<Option<View>, PluginError> {
    let info = host::run("drawing.view.inspect", json!({ "view": id }))?;
    let direction = &info["direction"];
    let (Some(towards), Some(x), Some(y)) = (
        point(&direction["direction"]),
        point(&direction["x"]),
        point(&direction["y"]),
    ) else {
        return Ok(None);
    };
    let scale = info["settings"]["scale"]["value"]
        .as_str()
        .and_then(|text| text.split_once(':'))
        .and_then(|(a, b)| Some(a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?));
    let pair = |value: &Value| Some([value[0].as_f64()?, value[1].as_f64()?]);
    let (Some(scale), Some(min), Some(max), Some(from)) = (
        scale,
        pair(&info["boundary_mm"]["min"]),
        pair(&info["boundary_mm"]["max"]),
        pair(&info["extents"]["min"]),
    ) else {
        return Ok(None);
    };
    let rotated = info["rotation"].as_f64().unwrap_or(0.0) != 0.0;
    if rotated || dot(towards, axis).abs() > 0.001 {
        return Ok(None);
    }
    Ok(Some(View {
        id: id.to_string(),
        scale,
        origin: [min[0] - scale * from[0], min[1] - scale * from[1]],
        min,
        max,
        x,
        y,
    }))
}

/// Есть ли у глухого отверстия конус от сверла: SolidCraft о нём не говорит.
fn has_tip(hole: &Value, center: Point, axis: Point) -> Result<bool, PluginError> {
    let (Some(depth), Some(diameter)) = (hole["depth"].as_f64(), hole["diameter"].as_f64()) else {
        return Ok(false);
    };
    if hole["through"] == true {
        return Ok(false);
    }
    let below = depth + diameter / 20.0;
    let probe: Point = std::array::from_fn(|i| center[i] + axis[i] * below);
    let reply = host::run(
        "inspect.classify_points",
        json!({ "body": hole["body"], "points": [probe] }),
    )?;
    Ok(reply["results"][0]["class"] != "inside")
}

/// Чертит разрез отверстия на виде. `false`: в области разреза есть ещё пустоты.
fn put(view: &View, hole: &Value, name: &str) -> Result<bool, PluginError> {
    let (Some(center), Some(axis), Some(diameter), Some(depth)) = (
        point(&hole["center"]),
        point(&hole["axis"]),
        hole["diameter"].as_f64(),
        hole["depth"].as_f64(),
    ) else {
        return Err(host::invalid("hole", "отверстие без размеров"));
    };
    let k = view.scale;
    let pair = |value: &Value, second: &str| {
        Some((value["diameter"].as_f64()? * k, value[second].as_f64()?))
    };
    let bore = Bore {
        diameter: diameter * k,
        depth: depth * k,
        through: hole["through"] == true,
        counterbore: pair(&hole["counterbore"], "depth").map(|(d, h)| (d, h * k)),
        countersink: pair(&hole["countersink"], "angle_deg"),
        tip: has_tip(hole, center, axis)?,
    };
    let flat = [dot(axis, view.x), dot(axis, view.y)];
    let frame = Frame {
        entry: [
            view.origin[0] + k * dot(center, view.x),
            view.origin[1] + k * dot(center, view.y),
        ],
        axis: flat,
        min: view.min,
        max: view.max,
    };
    let drawn = local_section::draw(&bore, &frame);

    // Штриховать можно только сплошной материал: проверяем точки секущей плоскости.
    let across: Point = std::array::from_fn(|i| view.x[i] * -flat[1] + view.y[i] * flat[0]);
    let mut probes: Vec<Point> = Vec::new();
    for region in &drawn.regions {
        let low: [f64; 2] =
            std::array::from_fn(|i| region.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min));
        let high: [f64; 2] = std::array::from_fn(|i| {
            region
                .iter()
                .map(|p| p[i])
                .fold(f64::NEG_INFINITY, f64::max)
        });
        let mut px = low[0] + 1.0;
        while px < high[0] {
            let mut py = low[1] + 1.0;
            while py < high[1] {
                if local_section::inside(region, [px, py], 0.8) {
                    let d = [px - frame.entry[0], py - frame.entry[1]];
                    let s = (d[0] * flat[0] + d[1] * flat[1]) / k;
                    let t = (d[1] * flat[0] - d[0] * flat[1]) / k;
                    probes.push(std::array::from_fn(|i| {
                        center[i] + axis[i] * s + across[i] * t
                    }));
                }
                py += 2.0;
            }
            px += 2.0;
        }
    }
    if !probes.is_empty() {
        let reply = host::run(
            "inspect.classify_points",
            json!({ "body": hole["body"], "points": probes }),
        )?;
        let empty = reply["results"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| r["class"] == "outside");
        if empty {
            return Ok(false);
        }
    }

    let middle = [
        (view.min[0] + view.max[0]) / 2.0,
        (view.min[1] + view.max[1]) / 2.0,
    ];
    let mut pieces = Vec::new();
    for (lines, kind) in [(&drawn.thick, "visible"), (&drawn.thin, "thin")] {
        for line in lines {
            let path: Vec<Value> = line
                .windows(2)
                .filter(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) > 0.001)
                .map(|w| {
                    json!({ "type": "line",
                        "a": [w[0][0] - middle[0], w[0][1] - middle[1]],
                        "b": [w[1][0] - middle[0], w[1][1] - middle[1]] })
                })
                .collect();
            if !path.is_empty() {
                pieces.push(json!({ "stroke": { "path": path, "line": kind } }));
            }
        }
    }
    let symbol = host::run(
        "drawing.symbol.define",
        json!({ "name": name, "pieces": pieces }),
    )?;
    host::run(
        "drawing.symbol.place",
        json!({ "symbol": symbol["symbol"], "anchor": { "view": view.id }, "at": [0.0, 0.0] }),
    )?;
    Ok(true)
}

/// Значки разрезов открытого чертежа: id, имя вида и ключ отверстия.
fn placed() -> Result<Vec<(Value, String, String)>, PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    Ok(inspected["symbols"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|symbol| {
            let (view, key) = symbol["name"]
                .as_str()?
                .strip_prefix(NAME)?
                .split_once(' ')?;
            Some((symbol["id"].clone(), view.to_string(), key.to_string()))
        })
        .collect())
}

fn remove(symbol: &Value) -> Result<(), PluginError> {
    host::run(
        "drawing.symbol.delete",
        json!({ "symbol": symbol, "placements": "delete" }),
    )?;
    Ok(())
}

/// Виды открытого чертежа, кроме разрезов.
fn view_ids() -> Result<Vec<String>, PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    Ok(inspected["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|sheet| sheet["views"].as_array().into_iter().flatten())
        .filter(|view| view["kind"] != "section" && view["kind"] != "detail")
        .filter_map(|view| view["id"].as_str().map(str::to_string))
        .collect())
}

pub fn add() -> Result<Value, PluginError> {
    let holes = holes::model_holes()?;
    let Some(at) = chosen(&holes)? else {
        return Ok(say(
            "Щёлкните в модели по стенке или кромке отверстия и нажмите «Местный разрез» ещё раз.",
        ));
    };
    let hole = &holes[at];
    let (Some(key), Some(axis)) = (key(&holes, at), point(&hole["axis"])) else {
        return Ok(say(
            "Это отверстие разрезать не получится: не из чего оно сделано.",
        ));
    };
    if hole["stages"].is_array() {
        return Ok(say(
            "Ступенчатые отверстия такой формы пока не разрезаются.",
        ));
    }
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings.iter().find(|d| d["open"] == true);
    // Открытый чертёж смотрим первым.
    let order = before
        .into_iter()
        .chain(drawings.iter().filter(|d| d["open"] != true));
    // Значки плагина мышью не выделяются, а отмена их не трогает: убирает повторное нажатие.
    let mut removed = false;
    for drawing in order.clone() {
        super::mass::open(&drawing["id"])?;
        for (symbol, _, old) in placed()? {
            if old == key {
                remove(&symbol)?;
                removed = true;
            }
        }
    }
    let mut outcome = None;
    'drawings: for drawing in order.filter(|_| !removed) {
        super::mass::open(&drawing["id"])?;
        for id in view_ids()? {
            let Some(view) = view(&id, axis)? else {
                continue;
            };
            let name = format!("{NAME}{id} {key}");
            outcome = Some(put(&view, hole, &name)?);
            break 'drawings;
        }
    }
    match before {
        Some(drawing) => super::mass::open(&drawing["id"])?,
        None if !drawings.is_empty() => {
            host::run("drawing.close", json!({}))?;
        }
        None => {}
    }
    if removed {
        return Ok(say("Местный разрез убран."));
    }
    Ok(match outcome {
        Some(true) => say(
            "Местный разрез начерчен. Ещё одно нажатие уберёт его. После правки модели нажмите «Оформить по ГОСТ».",
        ),
        Some(false) => say(
            "Рядом с отверстием есть другая пустота, разрез не начерчен. Сделайте обычный разрез.",
        ),
        None => say(
            "Нет вида, на котором это отверстие видно сбоку. Добавьте такой вид и нажмите ещё раз.",
        ),
    })
}

/// Для «Оформить по ГОСТ»: переделывает разрезы на всех чертежах по нынешней модели. Возвращает,
/// сколько пришлось убрать, потому что отверстия или вида больше нет.
pub fn update() -> Result<usize, PluginError> {
    let holes = holes::model_holes()?;
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings.iter().find(|d| d["open"] == true);
    let mut lost = 0;
    for drawing in &drawings {
        super::mass::open(&drawing["id"])?;
        let views = view_ids()?;
        for (symbol, id, key) in placed()? {
            remove(&symbol)?;
            let done = match find(&holes, &key) {
                Some(hole) if views.contains(&id) => match point(&hole["axis"]) {
                    Some(axis) => match view(&id, axis)? {
                        Some(view) => put(&view, hole, &format!("{NAME}{id} {key}"))?,
                        None => false,
                    },
                    None => false,
                },
                _ => false,
            };
            lost += usize::from(!done);
        }
    }
    match before {
        Some(drawing) => super::mass::open(&drawing["id"])?,
        None if !drawings.is_empty() => {
            host::run("drawing.close", json!({}))?;
        }
        None => {}
    }
    Ok(lost)
}
