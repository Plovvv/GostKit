//! Номера позиций на сборочном чертеже: где встают полки линий-выносок.
//!
//! ГОСТ Р 2.109-2023, пункт 7.3: номера на полках линий-выносок (7.3.1), параллельно основной
//! надписи, вне контура изображения, по возможности в колонку (7.3.3), шрифт на один-два размера
//! больше размерных чисел (примечание к 7.3.4), для группы крепежа общая выноска с номерами сверху
//! вниз по возрастанию (7.3.5).

use gost_model::StandardRef;

/// Высота прописных номера, мм: на один-два размера больше размерных чисел.
pub const CAP: f64 = 7.0;
/// Шаг полок в общей выноске, мм.
pub const STEP: f64 = 10.0;
/// Длина полки, мм.
pub const SHELF: f64 = 12.0;
/// Отступ колонки от контура изображения, мм.
const MARGIN: f64 = 12.0;

pub fn reference(clause: &str) -> StandardRef {
    StandardRef {
        standard: "ГОСТ Р 2.109".into(),
        year: 2023,
        amendment: None,
        clause: clause.into(),
    }
}

/// Одна выноска: точка на детали от середины вида (мм листа) и сколько номеров на ней.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub point: [f64; 2],
    pub numbers: usize,
}

/// Где встала выноска: начало верхней полки и в какую сторону полка идёт.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub elbow: [f64; 2],
    pub right: bool,
}

/// Колонки слева и справа от изображения. `half`: половины ширины и высоты вида, мм.
/// Порядок ответа тот же, что у `marks`.
pub fn layout(marks: &[Mark], half: [f64; 2]) -> Vec<Placed> {
    let mut placed = vec![
        Placed {
            elbow: [0.0, 0.0],
            right: true,
        };
        marks.len()
    ];
    for right in [false, true] {
        let mut side: Vec<(usize, &Mark)> = marks
            .iter()
            .enumerate()
            .filter(|(_, m)| (m.point[0] >= 0.0) == right)
            .collect();
        // Сверху вниз по высоте точки: так выноски не пересекаются.
        side.sort_by(|a, b| b.1.point[1].total_cmp(&a.1.point[1]));
        let x = if right { 1.0 } else { -1.0 } * (half[0] + MARGIN);
        let mut limit = f64::INFINITY;
        for (at, mark) in side {
            let y = (mark.point[1] + 6.0).min(limit);
            if let Some(slot) = placed.get_mut(at) {
                *slot = Placed {
                    elbow: [x, y],
                    right,
                };
            }
            limit = y - mark.numbers.max(1) as f64 * STEP - 2.0;
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(x: f64, y: f64, numbers: usize) -> Mark {
        Mark {
            point: [x, y],
            numbers,
        }
    }

    #[test]
    fn one_column_per_side_without_overlap() {
        let placed = layout(
            &[mark(10.0, 0.0, 3), mark(20.0, -2.0, 1), mark(-5.0, 0.0, 1)],
            [50.0, 40.0],
        );
        assert_eq!(placed[0].elbow, [62.0, 6.0]);
        assert_eq!(placed[1].elbow[0], 62.0);
        // Ниже трёх полок общей выноски.
        assert!(placed[1].elbow[1] <= 6.0 - 3.0 * STEP);
        assert_eq!(placed[2].elbow, [-62.0, 6.0]);
        assert!(!placed[2].right);
    }
}
