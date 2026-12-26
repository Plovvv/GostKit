//! «Позиция» и обновление позиций на сборочном чертеже.
//!
//! Человек щёлкает в модели по грани детали, номер берётся из спецификации (она строится по модели
//! заново, модель не меняется). Выноска это один значок SolidCraft на виде: точка, линия, полка и
//! номер. В имени значка записано, на какие детали он показывает, по этому имени выноски потом
//! переставляются и обновляются.
//!
//! Вторая дорога: человек ставит на чертеже штатную «Позиционную выноску» SolidCraft, а
//! «Оформить позиции» заменяет кружок примечанием с выноской. Такое примечание SolidCraft даёт
//! таскать мышью, значок плагина нет. Полку, черту общей выноски и точку на конце линии рисуют знаки
//! шрифта GostKit (`fonts/shelf.py`): точка это второе примечание, линия это значок. Где для точки
//! нет места, выноска остаётся стрелкой на кромке (ГОСТ 2.316-2008, п. 4.7).
//!
//! Кружки крепежа, поставленные рядом, сливаются в общую выноску столбиком (п. 7.3.5 ГОСТ Р 2.109).

use super::FONT;
use super::spec::{DRAWING as SPEC, is_assembly};
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::positions::{self as rules, CAP, Mark, SHELF, STEP};
use gost_model::Section;
use gost_solidcraft::bom_import;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const NAME: &str = "gostkit-pos ";
const DOT: f64 = 0.8;
/// Порядок целиком: «Позиция» на чертеже или без грани объясняет, с чего начать.
const HOWTO: &str = "Позиции ставятся так:\n1. «Спецификация».\n\
    2. Чертёж сборки с видом.\n3. Вверху слева «Дизайн».\n4. Щёлкните по грани детали.\n\
    5. «Позиция».\n6. Вернитесь в «Чертёж».";

type Point = [f64; 3];

fn point(value: &Value) -> Option<Point> {
    Some([value[0].as_f64()?, value[1].as_f64()?, value[2].as_f64()?])
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Деталь, на которую показывает выноска: путь вхождения и точка на ней.
#[derive(Clone)]
struct Part {
    path: Value,
    point: Point,
}

/// Номер из спецификации и крепёж ли это.
#[derive(Clone, Copy)]
struct Position {
    number: u32,
    standard: bool,
}

/// Номера позиций по определениям компонентов первого уровня.
fn positions() -> Result<BTreeMap<u64, Position>, PluginError> {
    let root = host::run("document.metadata", json!({}))?;
    let top = host::run("assembly.bom", json!({ "levels": "top" }))?;
    let all = host::run("assembly.bom", json!({ "levels": "all" }))?;
    let import = bom_import::import(&top, &all, &root, &[]);
    let spec = gost_core::spec::build(&import.assembly);
    let mut found = BTreeMap::new();
    for group in &spec.groups {
        for row in &group.rows {
            let (Some(number), Some((_, line))) =
                (row.position, import.rows.iter().find(|r| r.0 == row.item))
            else {
                continue;
            };
            let position = Position {
                number,
                standard: group.section == Some(Section::StandardProducts),
            };
            let components = top["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["item"].as_u64() == Some(*line))
                .and_then(|r| r["components"].as_array());
            for component in components.into_iter().flatten().filter_map(Value::as_u64) {
                found.insert(component, position);
            }
        }
    }
    Ok(found)
}

/// Вхождения модели по номеру: определение и имя.
type Occurrences = BTreeMap<u64, (u64, String)>;

fn occurrences() -> Result<Occurrences, PluginError> {
    let list = host::run("component.list", json!({}))?;
    Ok(list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| c["children"].as_array().into_iter().flatten())
        .filter_map(|o| {
            let name = o["name"].as_str().unwrap_or_default().to_string();
            Some((o["id"].as_u64()?, (o["component"].as_u64()?, name)))
        })
        .collect())
}

fn position_of(
    path: &Value,
    occurrences: &Occurrences,
    positions: &BTreeMap<u64, Position>,
) -> Option<Position> {
    let top = path[0].as_u64()?;
    positions.get(&occurrences.get(&top)?.0).copied()
}

/// Занятое телами место в модели по их именам в сборке.
type Boxes = BTreeMap<String, [Point; 2]>;

fn boxes() -> Result<Boxes, PluginError> {
    let measured = host::run("inspect.measure", json!({}))?;
    Ok(measured["bodies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|body| {
            let name = body["name"].as_str()?.to_string();
            let bbox = &body["bbox"];
            Some((name, [point(&bbox["min"])?, point(&bbox["max"])?]))
        })
        .collect())
}

/// Вид чертежа, на который ставятся выноски.
struct View {
    drawing: Value,
    id: Value,
    /// Середина изображения в осях вида, мм модели.
    middle: [f64; 2],
    scale: f64,
    /// Половины ширины и высоты на листе, мм.
    half: [f64; 2],
    origin: Point,
    x: Point,
    y: Point,
    towards: Point,
    turn: f64,
    bodies: Vec<Value>,
}

impl View {
    fn read(drawing: &Value, id: &Value) -> Result<Option<View>, PluginError> {
        let info = host::run("drawing.view.inspect", json!({ "view": id }))?;
        let direction = &info["direction"];
        let pair = |v: &Value| Some([v[0].as_f64()?, v[1].as_f64()?]);
        let read = || {
            let min = pair(&info["boundary_mm"]["min"])?;
            let max = pair(&info["boundary_mm"]["max"])?;
            let low = pair(&info["extents"]["min"])?;
            let high = pair(&info["extents"]["max"])?;
            let width = high[0] - low[0];
            let turn = info["rotation"].as_f64().unwrap_or(0.0).to_radians();
            // Масштаб по тому, что нарисовано; у повёрнутого вида рамка на листе другая.
            let scale = scale(info["settings"]["scale"]["value"].as_str()?)?;
            (width > 0.0).then_some(View {
                drawing: drawing.clone(),
                id: id.clone(),
                middle: [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0],
                scale,
                half: [(max[0] - min[0]) / 2.0, (max[1] - min[1]) / 2.0],
                origin: point(&direction["origin"])?,
                x: point(&direction["x"])?,
                y: point(&direction["y"])?,
                towards: point(&direction["direction"])?,
                turn,
                bodies: info["bodies"].as_array().cloned().unwrap_or_default(),
            })
        };
        Ok(read())
    }

    /// Точка модели на листе, мм от середины вида.
    fn project(&self, p: Point) -> [f64; 2] {
        let d = [
            p[0] - self.origin[0],
            p[1] - self.origin[1],
            p[2] - self.origin[2],
        ];
        let u = (dot(d, self.x) - self.middle[0]) * self.scale;
        let v = (dot(d, self.y) - self.middle[1]) * self.scale;
        let (sin, cos) = self.turn.sin_cos();
        [u * cos - v * sin, u * sin + v * cos]
    }

    fn draws(&self, path: &Value) -> bool {
        self.bodies
            .iter()
            .any(|b| b["path"] == *path && b["drawn"] != false)
    }

    /// Закрыта ли точка телами, стоящими между ней и зрителем. Проверяются точки на луче к
    /// зрителю с шагом 1 мм (на больших сборках шаг крупнее и тонкую деталь можно проскочить).
    fn hidden(&self, p: Point, occurrences: &Occurrences) -> Result<bool, PluginError> {
        let reach = (self.half[0].max(self.half[1]) * 2.0 / self.scale).max(1.0);
        let step = (reach / 250.0).max(1.0);
        let ray: Vec<Point> = (0..250)
            .map(|i| {
                let t = 0.05 + f64::from(i) * step;
                [
                    p[0] - self.towards[0] * t,
                    p[1] - self.towards[1] * t,
                    p[2] - self.towards[2] * t,
                ]
            })
            .collect();
        for body in self.bodies.iter().filter(|b| b["drawn"] != false) {
            let Some(name) = self.world_name(body, occurrences) else {
                continue;
            };
            // Тело, которое SolidCraft не назвал так же, не проверяется: не мешаем ставить номер.
            let Ok(reply) = host::run(
                "inspect.classify_points",
                json!({ "body": name, "points": ray }),
            ) else {
                continue;
            };
            let inside = reply["results"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|r| r["class"] == "inside");
            if inside {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Точка внутри видимой части детали рядом с `edge`, мм на виде: сверху лежит она же и на
    /// миллиметр вокруг. Нет такой, значит места мало и выноска остаётся стрелкой на кромке.
    fn inside(
        &self,
        path: &Value,
        edge: Point,
        occurrences: &Occurrences,
        boxes: &Boxes,
    ) -> Result<Option<[f64; 2]>, PluginError> {
        let shift = |p: Point, axis: Point, by: f64| {
            [
                p[0] + axis[0] * by,
                p[1] + axis[1] * by,
                p[2] + axis[2] * by,
            ]
        };
        // Тела вида с их занятым местом в осях вида (по горизонтали, по вертикали, в глубину).
        let mut bodies: Vec<(String, bool, [[f64; 2]; 3])> = self
            .bodies
            .iter()
            .filter(|b| b["drawn"] != false)
            .filter_map(|b| {
                let name = self.world_name(b, occurrences)?;
                let [min, max] = boxes.get(&name)?;
                let spans = [self.x, self.y, self.towards].map(|axis| {
                    let ends = |i: usize| {
                        let (a, b) = (min[i] * axis[i], max[i] * axis[i]);
                        [a.min(b), a.max(b)]
                    };
                    let [x, y, z] = [ends(0), ends(1), ends(2)];
                    [x[0] + y[0] + z[0], x[1] + y[1] + z[1]]
                });
                Some((name, b["path"] == *path, spans))
            })
            .collect();
        // Ближние к зрителю первыми.
        bodies.sort_by(|a, b| a.2[2][0].total_cmp(&b.2[2][0]));
        let millimetre = 1.0 / self.scale;
        for far in [3.0, 5.0, 2.0] {
            for (axis, side) in [(self.x, -1.0), (self.x, 1.0), (self.y, -1.0), (self.y, 1.0)] {
                let at = shift(edge, axis, side * far * millimetre);
                let around = [
                    at,
                    shift(at, self.x, millimetre),
                    shift(at, self.x, -millimetre),
                    shift(at, self.y, millimetre),
                    shift(at, self.y, -millimetre),
                ];
                // Для каждого луча: глубина первого входа в тело и своё ли оно.
                let mut first: [Option<(f64, bool)>; 5] = [None; 5];
                for (name, own, [across, up, depth]) in &bodies {
                    if first.iter().all(|h| h.is_some_and(|(w, _)| w <= depth[0])) {
                        break;
                    }
                    let within = |p: Point| {
                        (across[0]..=across[1]).contains(&dot(p, self.x))
                            && (up[0]..=up[1]).contains(&dot(p, self.y))
                    };
                    let rays: Vec<usize> = (0..5).filter(|i| within(around[*i])).collect();
                    if rays.is_empty() {
                        continue;
                    }
                    let step = ((depth[1] - depth[0]) / 40.0).max(0.25);
                    let depths: Vec<f64> = (0..40)
                        .map(|i| depth[0] + 0.05 + f64::from(i) * step)
                        .take_while(|w| *w < depth[1])
                        .collect();
                    if depths.is_empty() {
                        continue;
                    }
                    let points: Vec<Point> = rays
                        .iter()
                        .flat_map(|i| {
                            let p = around[*i];
                            let here = dot(p, self.towards);
                            depths.iter().map(move |w| shift(p, self.towards, w - here))
                        })
                        .collect();
                    let Ok(reply) = host::run(
                        "inspect.classify_points",
                        json!({ "body": name, "points": points }),
                    ) else {
                        continue;
                    };
                    let classes = reply["results"].as_array().cloned().unwrap_or_default();
                    for (i, ray) in rays.iter().zip(classes.chunks(depths.len())) {
                        let entry = ray
                            .iter()
                            .position(|r| r["class"] == "inside")
                            .and_then(|k| depths.get(k));
                        if let Some(&w) = entry
                            && first[*i].is_none_or(|(old, _)| w < old)
                        {
                            first[*i] = Some((w, *own));
                        }
                    }
                }
                if first.iter().all(|hit| hit.is_some_and(|(_, own)| own)) {
                    return Ok(Some(self.project(at)));
                }
            }
        }
        Ok(None)
    }

    /// Имя тела в сборке: у первого вхождения как у детали, у остальных с именами вхождений.
    fn world_name(&self, body: &Value, occurrences: &Occurrences) -> Option<String> {
        let source = body["body"].as_str()?;
        let first = self.bodies.iter().find(|b| b["body"] == body["body"])?;
        if first["path"] == body["path"] {
            return Some(source.to_string());
        }
        let names: Vec<&str> = body["path"]
            .as_array()?
            .iter()
            .filter_map(|id| Some(occurrences.get(&id.as_u64()?)?.1.as_str()))
            .collect();
        Some(format!("{source} ({})", names.join("/")))
    }
}

/// Вид для выноски или почему его нет.
enum Chosen {
    View(Box<View>),
    /// Деталь нарисована, но закрыта другими.
    Hidden,
    /// Детали нет ни на одном виде.
    Absent,
    /// Видов нет совсем.
    NoViews,
}

/// «1:2» это 0,5.
fn scale(text: &str) -> Option<f64> {
    let (paper, model) = text.split_once(':')?;
    let ratio = paper.trim().parse::<f64>().ok()? / model.trim().parse::<f64>().ok()?;
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}

/// Вид, где выбранную точку видно. Открытый чертёж важнее, из видов тот, на который грань смотрит.
/// Оставляет открытым чертёж найденного вида.
fn choose(
    drawings: &[Value],
    part: &Part,
    normal: Option<Point>,
    occurrences: &Occurrences,
) -> Result<Chosen, PluginError> {
    let mut ordered: Vec<&Value> = drawings.iter().filter(|d| d["name"] != SPEC).collect();
    ordered.sort_by_key(|d| d["open"] != true);
    let (mut views, mut drawn) = (false, false);
    let mut best: Option<(f64, View)> = None;
    for drawing in ordered {
        super::mass::open(&drawing["id"])?;
        let inspected = host::run("drawing.inspect", json!({}))?;
        for sheet in inspected["sheets"].as_array().into_iter().flatten() {
            for view in sheet["views"].as_array().into_iter().flatten() {
                views = true;
                if view["kind"] == "section" {
                    continue;
                }
                let Some(view) = View::read(&drawing["id"], &view["id"])? else {
                    continue;
                };
                if !view.draws(&part.path) {
                    continue;
                }
                drawn = true;
                let facing = normal.map_or(0.0, |n| -dot(n, view.towards));
                // Грань смотрит от нас: на этом виде её не видно.
                if facing < -0.1 || view.hidden(part.point, occurrences)? {
                    continue;
                }
                if best
                    .as_ref()
                    .is_none_or(|(score, _)| facing > *score + 1e-6)
                {
                    best = Some((facing, view));
                }
            }
        }
        // Дальше открытого чертежа не идём, если на нём нашлось.
        if best.is_some() {
            break;
        }
    }
    Ok(match best {
        Some((_, view)) => {
            super::mass::open(&view.drawing)?;
            Chosen::View(Box::new(view))
        }
        None if drawn => Chosen::Hidden,
        None if views => Chosen::Absent,
        None => Chosen::NoViews,
    })
}

/// Выноски открытого чертежа: значок, вид и детали.
fn marks() -> Result<Vec<(Value, Value, Vec<Part>)>, PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    Ok(inspected["symbols"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|symbol| {
            let data = symbol["name"].as_str()?.strip_prefix(NAME)?;
            let data: Value = serde_json::from_str(data).ok()?;
            let parts = data["p"]
                .as_array()?
                .iter()
                .filter_map(|p| {
                    Some(Part {
                        path: p[0].clone(),
                        point: point(&p[1])?,
                    })
                })
                .collect();
            Some((symbol["id"].clone(), data["v"].clone(), parts))
        })
        .collect())
}

fn remove(symbol: &Value) -> Result<(), PluginError> {
    host::run(
        "drawing.symbol.delete",
        json!({ "symbol": symbol, "placements": "delete" }),
    )
    .map(|_| ())
}

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({ "stroke": { "path": [{ "type": "line", "a": a, "b": b }], "line": "thin" } })
}

fn disc(at: [f64; 2]) -> Value {
    let corner = |i: u32| {
        let angle = f64::from(i) * std::f64::consts::TAU / 12.0;
        [at[0] + DOT * angle.cos(), at[1] + DOT * angle.sin()]
    };
    let path: Vec<Value> = (0..12)
        .map(|i| json!({ "type": "line", "a": corner(i), "b": corner((i + 1) % 12) }))
        .collect();
    json!({ "fill": { "path": path } })
}

/// Рисует выноски вида заново: колонки зависят от всех выносок сразу.
fn draw(view: &View, groups: &[Vec<(u32, Part)>]) -> Result<(), PluginError> {
    let anchors: Vec<Mark> = groups
        .iter()
        .map(|group| Mark {
            point: group
                .first()
                .map_or([0.0, 0.0], |(_, part)| view.project(part.point)),
            numbers: group.len(),
        })
        .collect();
    let placed = rules::layout(&anchors, view.half);
    for ((group, mark), place) in groups.iter().zip(&anchors).zip(placed) {
        let [x, y] = place.elbow;
        let end = if place.right { x + SHELF } else { x - SHELF };
        let mut pieces = vec![disc(mark.point), line(mark.point, place.elbow)];
        let mut low = y;
        for (i, (number, _)) in group.iter().enumerate() {
            low = y - i as f64 * STEP;
            pieces.push(line([x, low], [end, low]));
            pieces.push(json!({ "text": {
                "at": [(x + end) / 2.0, low + 1.2 + CAP / 2.0],
                "content": [{ "text": number.to_string() }],
                "cap_mm": CAP,
                "align": "centre",
            }}));
        }
        if group.len() > 1 {
            pieces.push(line([x, y], [x, low]));
        }
        let parts: Vec<Value> = group
            .iter()
            .map(|(_, part)| json!([part.path, part.point]))
            .collect();
        let name = format!("{NAME}{}", json!({ "v": view.id, "p": parts }));
        let symbol = host::run(
            "drawing.symbol.define",
            json!({ "name": name, "pieces": pieces }),
        )?;
        host::run(
            "drawing.symbol.place",
            json!({ "symbol": symbol["symbol"], "anchor": { "view": view.id }, "at": [0.0, 0.0] }),
        )?;
    }
    Ok(())
}

/// Выбранные в модели детали с точкой и нормалью грани.
fn selected() -> Result<Vec<(Part, Option<Point>)>, PluginError> {
    let selection = host::run("selection.get", json!({}))?;
    Ok(selection["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let path = item["occurrence_path"].clone();
            path[0].as_u64()?;
            let part = Part {
                path,
                point: point(&item["point"]).or_else(|| point(&item["center"]))?,
            };
            Some((part, point(&item["surface"]["normal"])))
        })
        .collect())
}

pub fn add() -> Result<Value, PluginError> {
    if !is_assembly()? {
        return Ok(say(HOWTO));
    }
    let picked = selected()?;
    let Some((first, normal)) = picked.first().cloned() else {
        return Ok(say(HOWTO));
    };
    let occurrences = occurrences()?;
    let positions = positions()?;
    let mut group: Vec<(u32, Part)> = Vec::new();
    let mut standard = true;
    let mut unnumbered = 0;
    for (part, _) in picked {
        match position_of(&part.path, &occurrences, &positions) {
            Some(position) => {
                standard &= position.standard;
                if group.iter().all(|(n, _)| *n != position.number) {
                    group.push((position.number, part));
                }
            }
            None => unnumbered += 1,
        }
    }
    if group.is_empty() {
        return Ok(say(
            "У этой детали нет номера в спецификации: задайте ей «Раздел и формат детали».",
        ));
    }
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| d["id"].clone());
    let refusal = match choose(&drawings, &first, normal, &occurrences)? {
        Chosen::View(view) => Ok(view),
        Chosen::Hidden => Err(
            "Эту грань на чертеже не видно. Щёлкните по грани, которую видно на виде, или добавьте \
             вид, где деталь не закрыта.",
        ),
        Chosen::Absent => Err("Этой детали нет ни на одном виде чертежа: добавьте вид с ней."),
        Chosen::NoViews => Err(
            "Нет сборочного чертежа с видом. Создайте его (Файл, «Новый чертёж»), поставьте вид \
             сборки и нажмите ещё раз.",
        ),
    };
    let view = match refusal {
        Ok(view) => view,
        Err(message) => {
            restore(before)?;
            return Ok(say(message));
        }
    };
    if host::run("drawing.inspect", json!({}))?["font"] == "" {
        host::run("drawing.set", json!({ "font": FONT }))?;
    }
    let mut numbers: Vec<u32> = group.iter().map(|(n, _)| *n).collect();
    numbers.sort_unstable();
    // Крепёж, выбранный вместе, идёт на общей выноске от первой щёлкнутой детали (п. 7.3.5).
    let mut groups: Vec<Vec<(u32, Part)>> = if standard && group.len() > 1 {
        let anchor = group.first().map(|(_, part)| part.clone());
        group.sort_by_key(|(n, _)| *n);
        if let (Some(anchor), Some(top)) = (anchor, group.first_mut()) {
            top.1 = anchor;
        }
        vec![group]
    } else {
        group.into_iter().map(|one| vec![one]).collect()
    };
    // Прежние выноски этого вида; номер ставится один раз (п. 7.3.4), новый щелчок переносит.
    for (symbol, on, parts) in marks()? {
        if on != view.id {
            continue;
        }
        let kept: Vec<(u32, Part)> = parts
            .into_iter()
            .filter_map(|part| {
                let number = position_of(&part.path, &occurrences, &positions)?.number;
                (!numbers.contains(&number)).then_some((number, part))
            })
            .collect();
        if !kept.is_empty() {
            groups.push(kept);
        }
        remove(&symbol)?;
    }
    draw(&view, &groups)?;
    restore(before)?;
    let listed = numbers
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let mut message = format!("Позиция поставлена: {listed}.");
    if drawings.iter().all(|d| d["name"] != SPEC) {
        message += " Спецификации ещё нет: номер взят по составу сборки, сделайте её кнопкой \
                    «Спецификация».";
    }
    if unnumbered > 0 {
        message += &format!(" Без номера деталей: {unnumbered}, задайте им раздел.");
    }
    Ok(say(&message))
}

mod notes;

/// Переставляет все выноски позиций по нынешней модели и спецификации.
pub fn update() -> Result<Value, PluginError> {
    let list = host::run("drawing.list", json!({}))?;
    let drawings = list["drawings"].as_array().cloned().unwrap_or_default();
    let before = drawings
        .iter()
        .find(|d| d["open"] == true)
        .map(|d| d["id"].clone());
    let (mut count, mut lost) = (0usize, 0usize);
    let (occurrences, positions) = (occurrences()?, positions()?);
    let mut notes = notes::Done::default();
    for drawing in drawings.iter().filter(|d| d["name"] != SPEC) {
        super::mass::open(&drawing["id"])?;
        notes::arrange(&occurrences, &positions, &mut notes)?;
        let found = marks()?;
        if found.is_empty() {
            continue;
        }
        let mut views: Vec<Value> = Vec::new();
        for (_, view, _) in &found {
            if !views.contains(view) {
                views.push(view.clone());
            }
        }
        for id in views {
            let Some(view) = View::read(&drawing["id"], &id)? else {
                continue;
            };
            let mut groups = Vec::new();
            for (symbol, on, parts) in &found {
                if *on != id {
                    continue;
                }
                let mut kept: Vec<(u32, Part)> = Vec::new();
                for part in parts {
                    match position_of(&part.path, &occurrences, &positions) {
                        Some(p) if view.draws(&part.path) => kept.push((p.number, part.clone())),
                        _ => lost += 1,
                    }
                }
                // Номера на общей выноске по возрастанию, точка остаётся прежней.
                let anchor = kept.first().map(|(_, part)| part.clone());
                kept.sort_by_key(|(n, _)| *n);
                if let (Some(anchor), Some(top)) = (anchor, kept.first_mut()) {
                    top.1 = anchor;
                }
                if !kept.is_empty() {
                    count += kept.len();
                    groups.push(kept);
                }
                remove(symbol)?;
            }
            draw(&view, &groups)?;
        }
    }
    restore(before)?;
    let count = count + notes.count;
    let lost = lost + notes.lost;
    let mut message = format!("Позиций на чертеже: {count}.");
    if count == 0 {
        message = "Позиций нет. Поставьте на чертеже «Позиционную выноску» («Детали и таблицы») и \
                   нажмите ещё раз."
            .to_string();
    }
    if notes.unnumbered > 0 {
        message += &format!(
            " Кружков без номера в спецификации: {}, они оставлены.",
            notes.unnumbered
        );
    }
    if lost > 0 {
        message += &format!(" Убрано выносок к удалённым или скрытым деталям: {lost}.");
    }
    Ok(say(&message))
}

fn restore(before: Option<Value>) -> Result<(), PluginError> {
    match before {
        Some(id) => super::mass::open(&id),
        None => host::run("drawing.close", json!({})).map(|_| ()),
    }
}

fn say(message: &str) -> Value {
    host::say(message);
    json!({ "message": message })
}
