//! Позиции примечаниями SolidCraft: заменяют штатные кружки, их таскают мышью.

use super::{Boxes, Occurrences, Position, View, boxes, point, position_of};
use crate::craft::plugin::types::PluginError;
use crate::host;
use gost_core::positions::CAP;
use serde_json::{Value, json};
use std::collections::BTreeMap;

// Знаки шрифта GostKit, см. `fonts/shelf.py`.
const DIGIT: u32 = 0xE000;
const SPACER: char = '\u{E00A}';
const LEFT: char = '\u{E00C}';
const RIGHT: char = '\u{E00D}';
const BLANK: char = '\u{E00E}';
const HEX: u32 = 0xE010;
const DOT: char = '\u{E00F}';
/// Имя значка с линиями от точек к полкам.
const LINES: &str = "gostkit-line ";
/// Кружки крепежа не дальше этого друг от друга это один столбик, мм листа.
const NEAR: f64 = 16.0;
/// Шаг столбика: строка шрифта при высоте 7, мм листа.
const ROW: f64 = CAP * 2200.0 / 1400.0;

/// Что сделано со штатными выносками и примечаниями-позициями.
#[derive(Default)]
pub struct Done {
    pub count: usize,
    pub lost: usize,
    pub unnumbered: usize,
}

/// Одна выноска вида: уже оформленная или будущая на месте кружка.
struct Stack {
    note: Option<Value>,
    /// Путь вхождения и точка ребра для новой выноски.
    anchor: (Value, [f64; 3]),
    at: [f64; 2],
    /// Номер и определение компонента.
    items: Vec<(u32, u64)>,
    standard: bool,
    /// Конец линии на виде, мм по горизонтали от середины вида.
    tip: f64,
    /// Точка внутри детали вместо стрелки на кромке.
    dot: Option<Dot>,
    text: String,
}

/// Точка отдельным примечанием: её таскают мышью, как и полку.
#[derive(Clone)]
struct Dot {
    note: Option<Value>,
    at: [f64; 2],
}

/// Текст примечания-точки: знак и спрятанный компонент.
fn dot_text(component: u64) -> String {
    let mut text = DOT.to_string();
    text.extend(
        format!("{component:x}")
            .chars()
            .filter_map(|d| char::from_u32(HEX + d.to_digit(16)?)),
    );
    text
}

/// Текст примечания: по строке на номер, в строке полка, цифры и спрятанный компонент.
fn text(items: &[(u32, u64)], left: bool) -> String {
    let width = items
        .iter()
        .map(|(n, _)| n.to_string().len())
        .max()
        .unwrap_or(1);
    let mut lines: Vec<String> = Vec::new();
    for _ in 2..items.len() {
        lines.push(BLANK.to_string());
    }
    for (row, (number, component)) in items.iter().enumerate() {
        let digits = number.to_string();
        let pad = width - digits.len() + 1;
        let mut line = String::new();
        if row > 0 && left {
            line.push(LEFT);
        }
        line.extend(std::iter::repeat_n(SPACER, pad));
        line.extend(
            digits
                .chars()
                .filter_map(|d| char::from_u32(DIGIT + d.to_digit(10)?)),
        );
        line.extend(std::iter::repeat_n(SPACER, pad));
        if row > 0 && !left {
            line.push(RIGHT);
        }
        line.extend(
            format!("{component:x}")
                .chars()
                .filter_map(|d| char::from_u32(HEX + d.to_digit(16)?)),
        );
        lines.push(line);
    }
    if items.len() == 1 {
        lines.push(BLANK.to_string());
    }
    lines.join("\n")
}

/// Номера и компоненты из текста; пусто, если это не примечание-позиция.
fn read(text: &str) -> Vec<(u32, u64)> {
    let value = |line: &str, base: u32, radix: u32| {
        line.chars()
            .filter_map(|c| u32::from(c).checked_sub(base).filter(|d| *d < radix))
            .fold(None, |all: Option<u64>, d| {
                Some(all.unwrap_or(0) * u64::from(radix) + u64::from(d))
            })
    };
    text.lines()
        .filter_map(|line| {
            let number = u32::try_from(value(line, DIGIT, 10)?).ok()?;
            Some((number, value(line, HEX, 16)?))
        })
        .collect()
}

fn pair(value: &Value) -> Option<[f64; 2]> {
    Some([value[0].as_f64()?, value[1].as_f64()?])
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= NEAR
}

/// Рядом ли с какой-нибудь полкой столбика.
fn column_near(stack: &Stack, at: [f64; 2]) -> bool {
    let mut y = stack.at[1];
    stack.items.iter().any(|_| {
        let close = near([stack.at[0], y], at);
        y -= ROW;
        close
    })
}

/// Заменяет кружки открытого чертежа полками и сверяет номера уже оформленных.
pub fn arrange(
    occurrences: &Occurrences,
    positions: &BTreeMap<u64, Position>,
    done: &mut Done,
) -> Result<(), PluginError> {
    let inspected = host::run("drawing.inspect", json!({}))?;
    let views = inspected["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|sheet| sheet["views"].as_array().into_iter().flatten());
    // Где тела: нужно, только если есть новые кружки.
    let mut measured = None;
    for view in views {
        let Some(shape) = View::read(&Value::Null, &view["id"])? else {
            continue;
        };
        let mut dots = dots(view)?;
        let mut stacks = notes(view, &shape, positions, &mut dots, done)?;
        if measured.is_none() && view["balloons"].as_array().is_some_and(|b| !b.is_empty()) {
            measured = Some(boxes()?);
        }
        let empty = Boxes::new();
        let found = measured.as_ref().unwrap_or(&empty);
        balloons(
            view,
            &shape,
            occurrences,
            positions,
            found,
            &mut stacks,
            done,
        )?;
        write(view, stacks, done)?;
        // Точки без полки больше не нужны.
        for (_, dot) in dots {
            if let Some(id) = dot.note {
                host::run("drawing.note.delete", json!({ "note": id }))?;
            }
        }
    }
    Ok(())
}

/// Примечания-точки вида по компонентам.
fn dots(view: &Value) -> Result<BTreeMap<u64, Dot>, PluginError> {
    let mut found = BTreeMap::new();
    for id in view["notes"].as_array().into_iter().flatten() {
        let note = host::run("drawing.note.inspect", json!({ "note": id }))?;
        let text = note["text"].as_str().unwrap_or_default();
        let Some(rest) = text.strip_prefix(DOT) else {
            continue;
        };
        let component = rest.chars().fold(0u64, |all, c| {
            all * 16 + u64::from(u32::from(c).saturating_sub(HEX))
        });
        let at = pair(&note["record"]["at"]).unwrap_or_default();
        found.insert(
            component,
            Dot {
                note: Some(id.clone()),
                at,
            },
        );
    }
    Ok(found)
}

/// Уже оформленные выноски вида с номерами по нынешней спецификации.
fn notes(
    view: &Value,
    shape: &View,
    positions: &BTreeMap<u64, Position>,
    dots: &mut BTreeMap<u64, Dot>,
    done: &mut Done,
) -> Result<Vec<Stack>, PluginError> {
    let mut stacks = Vec::new();
    for id in view["notes"].as_array().into_iter().flatten() {
        let note = host::run("drawing.note.inspect", json!({ "note": id }))?;
        let old = note["text"].as_str().unwrap_or_default();
        let parts = read(old);
        if parts.is_empty() {
            continue;
        }
        let items: Vec<(u32, u64)> = parts
            .iter()
            .filter_map(|(_, c)| Some((positions.get(c)?.number, *c)))
            .collect();
        done.lost += parts.len() - items.len();
        if note["status"] != "ok" || items.is_empty() {
            host::run("drawing.note.delete", json!({ "note": id }))?;
            done.lost += items.len();
            continue;
        }
        let at = pair(&note["record"]["at"]).unwrap_or_default();
        // Полка без своей линии держится за точку; стёртая точка встаёт рядом заново.
        let dot = note["record"]["anchor"]["view"].is_string().then(|| {
            items
                .iter()
                .find_map(|(_, c)| dots.remove(c))
                .unwrap_or(Dot {
                    note: None,
                    at: [at[0] - 20.0, at[1] - 20.0],
                })
        });
        let tip = match &dot {
            Some(dot) => dot.at[0],
            None => point(&note["point"]).map_or(at[0], |p| shape.project(p)[0]),
        };
        stacks.push(Stack {
            note: Some(id.clone()),
            anchor: (Value::Null, [0.0; 3]),
            at,
            standard: items
                .iter()
                .all(|(_, c)| positions.get(c).is_some_and(|p| p.standard)),
            items,
            tip,
            dot,
            text: old.to_string(),
        });
    }
    Ok(stacks)
}

/// Добавляет кружки: крепёж рядом с крепежом идёт в его столбик.
fn balloons(
    view: &Value,
    shape: &View,
    occurrences: &Occurrences,
    positions: &BTreeMap<u64, Position>,
    boxes: &Boxes,
    stacks: &mut Vec<Stack>,
    done: &mut Done,
) -> Result<(), PluginError> {
    let mut found = Vec::new();
    for id in view["balloons"].as_array().into_iter().flatten() {
        let balloon = host::run("drawing.balloon.inspect", json!({ "balloon": id }))?;
        let path = balloon["occurrence"].clone();
        let component = path[0]
            .as_u64()
            .and_then(|top| Some(occurrences.get(&top)?.0));
        let (Some(position), Some(component), Some(edge), Some(at)) = (
            position_of(&path, occurrences, positions),
            component,
            point(&balloon["point"]),
            pair(&balloon["record"]["at"]),
        ) else {
            done.unnumbered += 1;
            continue;
        };
        let dot = shape
            .inside(&path, edge, occurrences, boxes)?
            .map(|at| Dot { note: None, at });
        let tip = dot
            .as_ref()
            .map_or_else(|| shape.project(edge)[0], |d| d.at[0]);
        found.push((
            id.clone(),
            Stack {
                note: None,
                anchor: (path, edge),
                at,
                items: vec![(position.number, component)],
                standard: position.standard,
                tip,
                dot,
                text: String::new(),
            },
        ));
    }
    // Верхний кружок столбика даёт ему линию.
    found.sort_by(|a, b| b.1.at[1].total_cmp(&a.1.at[1]));
    for (id, new) in found {
        // Номер ставится один раз (п. 7.3.4): новый кружок переносит его.
        for stack in stacks.iter_mut() {
            stack.items.retain(|(n, _)| *n != new.items[0].0);
        }
        match stacks
            .iter_mut()
            .find(|s| new.standard && s.standard && column_near(s, new.at))
        {
            Some(stack) => stack.items.extend(new.items),
            None => stacks.push(new),
        }
        host::run("drawing.balloon.delete", json!({ "balloon": id }))?;
    }
    Ok(())
}

fn write(view: &Value, stacks: Vec<Stack>, done: &mut Done) -> Result<(), PluginError> {
    let mut lines = Vec::new();
    for mut stack in stacks {
        stack.items.sort_unstable();
        done.count += stack.items.len();
        if stack.items.is_empty() {
            if let Some(id) = stack.note {
                host::run("drawing.note.delete", json!({ "note": id }))?;
            }
            continue;
        }
        // Черта общей выноски встаёт с той стороны, где конец линии.
        let left = stack.tip < stack.at[0];
        let content = text(&stack.items, left);
        if let Some(dot) = &stack.dot {
            lines.push(line(dot.at, shelf_end(&stack, left)));
            if dot.note.is_none()
                && let Some((_, component)) = stack.items.first()
            {
                add(view, dot.at, &dot_text(*component))?;
            }
        }
        match stack.note {
            Some(id) if content != stack.text => {
                host::run(
                    "drawing.note.edit",
                    json!({ "note": id, "set": { "content": content } }),
                )?;
            }
            Some(_) => {}
            None if stack.dot.is_some() => add(view, stack.at, &content)?,
            None => {
                let (path, edge) = stack.anchor;
                host::run(
                    "drawing.note.add",
                    json!({
                        "anchor": { "edge": {
                            "view": view["id"],
                            "edge": { "point": edge, "path": path },
                        }},
                        "at": stack.at,
                        "content": content,
                        "align": "centre",
                        "cap_mm": CAP,
                        "at_edge": "picked",
                    }),
                )?;
            }
        }
    }
    draw_lines(view, lines)
}

/// Примечание без своей линии: стоит на виде, где его оставят.
fn add(view: &Value, at: [f64; 2], content: &str) -> Result<(), PluginError> {
    host::run(
        "drawing.note.add",
        json!({
            "anchor": { "view": view["id"] },
            "at": at,
            "content": content,
            "align": "centre",
            "cap_mm": CAP,
        }),
    )
    .map(|_| ())
}

/// Конец верхней полки со стороны точки.
fn shelf_end(stack: &Stack, left: bool) -> [f64; 2] {
    let digits = stack
        .items
        .iter()
        .map(|(n, _)| n.to_string().len())
        .max()
        .unwrap_or(1);
    // Ширины знаков из `fonts/shelf.py`: половина цифры по краям и выступ 290.
    let half = (400.0 * (digits as f64 + 1.0) + 290.0) * CAP / 1400.0;
    let side = if left { -half } else { half };
    [stack.at[0] + side, stack.at[1]]
}

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({ "stroke": { "path": [{ "type": "line", "a": a, "b": b }], "line": "thin" } })
}

/// Линии вида заново: значок плагина мышью не таскают, он идёт за точкой и полкой по кнопке.
fn draw_lines(view: &Value, lines: Vec<Value>) -> Result<(), PluginError> {
    let name = format!("{LINES}{}", view["id"].as_str().unwrap_or_default());
    let inspected = host::run("drawing.inspect", json!({}))?;
    for symbol in inspected["symbols"].as_array().into_iter().flatten() {
        if symbol["name"] == name.as_str() {
            host::run(
                "drawing.symbol.delete",
                json!({ "symbol": symbol["id"], "placements": "delete" }),
            )?;
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    let symbol = host::run(
        "drawing.symbol.define",
        json!({ "name": name, "pieces": lines }),
    )?;
    host::run(
        "drawing.symbol.place",
        json!({ "symbol": symbol["symbol"], "anchor": { "view": view["id"] }, "at": [0.0, 0.0] }),
    )
    .map(|_| ())
}
