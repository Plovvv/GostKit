//! Занятые места листа: общее для знаков шероховатости и подписей отверстий.

use crate::craft::plugin::types::PluginError;
use crate::host;
use serde_json::Value;

/// Прямоугольник на листе: `[x0, y0, x1, y1]`.
pub type Area = [f64; 4];

/// Зазор вокруг знака и надписи, мм.
pub const GAP: f64 = 1.0;

pub fn shift(a: Area, by: [f64; 2]) -> Area {
    [a[0] + by[0], a[1] + by[1], a[2] + by[0], a[3] + by[1]]
}

pub fn crosses(a: Area, b: Area) -> bool {
    a[0] < b[2] + GAP && b[0] < a[2] + GAP && a[1] < b[3] + GAP && b[1] < a[3] + GAP
}

pub fn area(bounds: &Value) -> Option<Area> {
    Some([
        bounds["min"][0].as_f64()?,
        bounds["min"][1].as_f64()?,
        bounds["max"][0].as_f64()?,
        bounds["max"][1].as_f64()?,
    ])
}

/// Отрезок на листе.
pub type Segment = [[f64; 2]; 2];

/// Сколько чужих оформлений читать: у плагина 256 обращений к программе на команду.
pub const READ_LIMIT: usize = 150;

/// Что уже нарисовано на листе: прямоугольники видов и надписей, линии размеров и выносок,
/// отдельно надписи, через которые нельзя вести и саму выноску (ГОСТ 2.307, п. 5.31).
#[derive(Default)]
pub struct Busy {
    pub boxes: Vec<Area>,
    /// Рамки видов: выноске и подписи в них не место, а знак на линии стоит в своей.
    pub views: Vec<Area>,
    pub lines: Vec<Segment>,
    pub texts: Vec<Area>,
    pub read: usize,
}

impl Busy {
    /// Свободно ли место: `used` занимают полка и знак, `leader` идёт от стрелки до полки.
    pub fn free(&self, used: Area, leader: Segment) -> bool {
        !self.views.iter().any(|v| crosses(used, *v))
            && self.clear(used)
            && !self.texts.iter().any(|t| cuts(leader, *t))
    }

    /// Не задевает ли `used` чужие надписи и линии.
    pub fn clear(&self, used: Area) -> bool {
        !self.boxes.iter().any(|b| crosses(used, *b))
            && !self.lines.iter().any(|l| cuts(*l, grow(used, GAP)))
    }

    /// Разбирает `layout` размера, заметки или позиции: координаты в нём листовые.
    pub fn add(&mut self, layout: &Value) {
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

    pub fn annotations(
        &mut self,
        ids: &Value,
        command: &str,
        key: &str,
    ) -> Result<(), PluginError> {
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
pub fn around(points: &Value) -> Option<Area> {
    let points = points.as_array()?.iter().filter_map(xy);
    let a = points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, [x, y]| {
        [a[0].min(x), a[1].min(y), a[2].max(x), a[3].max(y)]
    });
    (a[0] <= a[2]).then_some(a)
}

pub fn grow(a: Area, by: f64) -> Area {
    [a[0] - by, a[1] - by, a[2] + by, a[3] + by]
}

/// Задевает ли отрезок прямоугольник (отсечение Лянга-Барски).
pub fn cuts([from, to]: Segment, a: Area) -> bool {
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

pub fn xy(value: &Value) -> Option<[f64; 2]> {
    Some([value[0].as_f64()?, value[1].as_f64()?])
}
