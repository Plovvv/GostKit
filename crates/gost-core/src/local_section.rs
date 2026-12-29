//! Местный разрез по оси отверстия (ГОСТ 2.305-2008, п. 6.7): что начертить поверх вида.
//!
//! Все величины в миллиметрах листа. Контур отверстия — основной линией, граница разреза —
//! сплошной тонкой волнистой (ГОСТ 2.303-68, табл. 1, п. 6), штриховка под 45° (ГОСТ 2.306-68).

/// Точка на листе.
pub type Point = [f64; 2];

/// Отверстие на листе: размеры уже умножены на масштаб вида.
#[derive(Debug, Clone, Copy)]
pub struct Bore {
    pub diameter: f64,
    /// Глубина от входа вместе с цековкой, без конуса сверла.
    pub depth: f64,
    pub through: bool,
    /// Диаметр и глубина цековки.
    pub counterbore: Option<(f64, f64)>,
    /// Диаметр на входе и полный угол зенковки, градусы.
    pub countersink: Option<(f64, f64)>,
    /// Дно с конусом от сверла.
    pub tip: bool,
}

/// Где отверстие на листе и сколько вокруг него детали.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// Центр входа.
    pub entry: Point,
    /// Единичное направление оси в глубь детали.
    pub axis: Point,
    /// Габарит вида: левый нижний и правый верхний угол.
    pub min: Point,
    pub max: Point,
}

/// Что начертить.
#[derive(Debug, Default)]
pub struct Drawing {
    /// Основные линии.
    pub thick: Vec<Vec<Point>>,
    /// Волнистая линия и штриховка.
    pub thin: Vec<Vec<Point>>,
    /// Заштрихованные области, замкнутые.
    pub regions: Vec<Vec<Point>>,
}

/// Материал, который разрез захватывает вокруг отверстия.
const MARGIN: f64 = 5.0;
/// Размах волнистой линии.
const WAVE: f64 = 0.55;
/// Шаг штриховки.
const HATCH: f64 = 2.5;
/// Половина угла при вершине сверла (118°).
const TIP_HALF: f64 = 59.0;

/// Отверстие вместе с разрезанным вокруг него материалом.
pub fn draw(bore: &Bore, frame: &Frame) -> Drawing {
    let Frame {
        entry,
        axis,
        min,
        max,
    } = *frame;
    let across = [-axis[1], axis[0]];
    // Точка по глубине `s` и отступу от оси `t`.
    let at = |s: f64, t: f64| {
        [
            entry[0] + axis[0] * s + across[0] * t,
            entry[1] + axis[1] * s + across[1] * t,
        ]
    };
    // Сколько от входа до края вида в этом направлении.
    let room = |d: Point| {
        (0..2)
            .filter(|&i| d[i].abs() > 1e-9)
            .map(|i| ((if d[i] > 0.0 { max[i] } else { min[i] }) - entry[i]) / d[i])
            .fold(f64::INFINITY, f64::min)
            .max(0.0)
    };

    let r = bore.diameter / 2.0;
    // Половина профиля от входа: (глубина, радиус).
    let mut profile: Vec<Point> = Vec::new();
    // Кромки, видимые поперёк отверстия: (глубина, радиус).
    let mut edges: Vec<Point> = Vec::new();
    if let Some((wide, deep)) = bore.counterbore {
        profile.extend([[0.0, wide / 2.0], [deep, wide / 2.0], [deep, r]]);
        edges.push([deep, r]);
    } else if let Some((wide, angle)) = bore.countersink {
        let deep = (wide / 2.0 - r) / (angle.to_radians() / 2.0).tan();
        profile.extend([[0.0, wide / 2.0], [deep, r]]);
        edges.push([deep, r]);
    } else {
        profile.push([0.0, r]);
    }
    let widest = profile[0][1];
    profile.push([bore.depth, r]);
    let mut end = bore.depth;
    if !bore.through {
        if bore.tip {
            end += r / TIP_HALF.to_radians().tan();
            profile.push([end, 0.0]);
            edges.push([bore.depth, r]);
        } else {
            profile.push([bore.depth, 0.0]);
        }
    }

    let mut drawing = Drawing::default();
    let side = |sign: f64| {
        profile
            .iter()
            .map(|p| at(p[0], sign * p[1]))
            .collect::<Vec<_>>()
    };
    drawing.thick.push(side(1.0));
    drawing.thick.push(side(-1.0));
    for [s, t] in edges {
        drawing.thick.push(vec![at(s, t), at(s, -t)]);
    }

    // Ширина разреза в каждую сторону от оси; `false` — упёрлись в контур, волны там нет.
    let width = |sign: f64| {
        let space = room([across[0] * sign, across[1] * sign]);
        let want = widest + MARGIN;
        if want + 1.0 < space {
            (want, true)
        } else {
            (space, false)
        }
    };
    let (up, up_wavy) = width(1.0);
    let (down, down_wavy) = width(-1.0);

    if bore.through {
        for (sign, w, wavy) in [(1.0, up, up_wavy), (-1.0, down, down_wavy)] {
            let border = line(at(0.0, sign * w), at(bore.depth, sign * w), wavy, 0.3);
            if wavy {
                drawing.thin.push(border.clone());
            }
            let mut region = border;
            region.extend(profile.iter().rev().map(|p| at(p[0], sign * p[1])));
            drawing.regions.push(region);
        }
    } else {
        let space = room(axis);
        let (depth, deep_wavy) = if end + MARGIN + 1.0 < space {
            (end + MARGIN, true)
        } else {
            (space, false)
        };
        let sides = [
            (at(0.0, up), at(depth, up), up_wavy, 0.3),
            (at(depth, up), at(depth, -down), deep_wavy, 2.0),
            (at(depth, -down), at(0.0, -down), down_wavy, 4.1),
        ];
        let mut region: Vec<Point> = Vec::new();
        for (from, to, wavy, phase) in sides {
            let border = line(from, to, wavy, phase);
            if wavy {
                drawing.thin.push(border.clone());
            }
            let skip = usize::from(!region.is_empty());
            region.extend(border.into_iter().skip(skip));
        }
        region.extend(side(-1.0));
        region.extend(side(1.0).into_iter().rev().skip(1));
        drawing.regions.push(region);
    }
    let hatch: Vec<Vec<Point>> = drawing.regions.iter().flat_map(|r| hatch(r)).collect();
    drawing.thin.extend(hatch);
    drawing
}

/// Отрезок, при `wavy` — волной; концы всегда на месте.
fn line(from: Point, to: Point, wavy: bool, phase: f64) -> Vec<Point> {
    if !wavy {
        return vec![from, to];
    }
    let d = [to[0] - from[0], to[1] - from[1]];
    let length = d[0].hypot(d[1]);
    let count = (length / 0.8).ceil().max(2.0) as usize;
    let normal = [-d[1] / length, d[0] / length];
    (0..=count)
        .map(|i| {
            let share = i as f64 / count as f64;
            let s = length * share;
            let fade = (s / 2.0).min((length - s) / 2.0).min(1.0);
            let k = WAVE * ((s * 0.7 + phase).sin() + 0.4 * (s * 1.46).sin()) * fade;
            [
                from[0] + d[0] * share + normal[0] * k,
                from[1] + d[1] * share + normal[1] * k,
            ]
        })
        .collect()
}

/// Штрихи под 45° внутри замкнутого многоугольника. Фаза общая для листа: соседние области
/// одной детали штрихуются согласованно (ГОСТ 2.306-68, п. 6).
fn hatch(region: &[Point]) -> Vec<Vec<Point>> {
    let step = HATCH * std::f64::consts::SQRT_2;
    let level = |p: Point| p[1] - p[0];
    let low = region
        .iter()
        .map(|&p| level(p))
        .fold(f64::INFINITY, f64::min);
    let high = region
        .iter()
        .map(|&p| level(p))
        .fold(f64::NEG_INFINITY, f64::max);
    let mut strokes = Vec::new();
    let mut n = (low / step).floor() + 1.0;
    while n * step < high {
        let c = n * step;
        let mut cuts: Vec<Point> = Vec::new();
        for (i, &a) in region.iter().enumerate() {
            let b = region[(i + 1) % region.len()];
            let (from, to) = (level(a) - c, level(b) - c);
            if (from > 0.0) != (to > 0.0) {
                let share = from / (from - to);
                cuts.push([a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share]);
            }
        }
        cuts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for pair in cuts.as_chunks::<2>().0 {
            if pair[1][0] - pair[0][0] > 0.3 {
                strokes.push(pair.to_vec());
            }
        }
        n += 1.0;
    }
    strokes
}

/// Лежит ли точка внутри замкнутого многоугольника не ближе `gap` к его сторонам.
pub fn inside(region: &[Point], p: Point, gap: f64) -> bool {
    let mut odd = false;
    for (i, &a) in region.iter().enumerate() {
        let b = region[(i + 1) % region.len()];
        let d = [b[0] - a[0], b[1] - a[1]];
        let square = d[0] * d[0] + d[1] * d[1];
        let share = if square > 0.0 {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (p[0] - a[0] - d[0] * share).hypot(p[1] - a[1] - d[1] * share) < gap {
            return false;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + d[0] * (p[1] - a[1]) / d[1] {
            odd = !odd;
        }
    }
    odd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blind() -> Bore {
        Bore {
            diameter: 12.0,
            depth: 30.0,
            through: false,
            counterbore: None,
            countersink: None,
            tip: false,
        }
    }

    /// Вход сверху детали 90×50, ось вниз.
    fn frame() -> Frame {
        Frame {
            entry: [65.0, 50.0],
            axis: [0.0, -1.0],
            min: [0.0, 0.0],
            max: [90.0, 50.0],
        }
    }

    #[test]
    fn hatch_stays_between_wave_and_hole() {
        let drawing = draw(&blind(), &frame());
        assert_eq!(drawing.regions.len(), 1);
        let region = &drawing.regions[0];
        assert!(inside(region, [56.0, 40.0], 0.1));
        assert!(!inside(region, [65.0, 40.0], 0.1), "в отверстии пусто");
        assert!(!inside(region, [40.0, 40.0], 0.1));
        assert!(drawing.thin.len() > 10);
    }

    #[test]
    fn through_hole_gives_two_regions() {
        let bore = Bore {
            depth: 50.0,
            through: true,
            ..blind()
        };
        let drawing = draw(&bore, &frame());
        assert_eq!(drawing.regions.len(), 2);
        assert!(!drawing.regions.iter().any(|r| inside(r, [65.0, 10.0], 0.1)));
    }

    #[test]
    fn no_wave_beyond_the_outline() {
        let mut near_edge = frame();
        near_edge.entry = [83.0, 50.0];
        let drawing = draw(&blind(), &near_edge);
        let right = drawing
            .thin
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(0.0, f64::max);
        assert!(right <= 90.0 + 1e-9, "{right}");
    }

    #[test]
    fn drill_point_adds_its_cone() {
        let bore = Bore {
            tip: true,
            ..blind()
        };
        let drawing = draw(&bore, &frame());
        let apex = drawing.thick[0].last().copied().unwrap_or_default();
        assert!((apex[1] - (50.0 - 30.0 - 6.0 / 59f64.to_radians().tan())).abs() < 1e-9);
    }
}
