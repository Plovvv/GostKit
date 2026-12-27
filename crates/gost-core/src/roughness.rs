//! Обозначение шероховатости (ГОСТ 2.309-73, изм. 1–3): из каких линий и надписей состоит знак.
//!
//! Начало координат это остриё знака на поверхности, `y` вверх, размеры в миллиметрах на листе.
//! Значение пишется под полкой, способ обработки над ней (черт. 1), ветви под 60° (черт. 2).

use gost_model::StandardRef;

/// Ссылка на пункт ГОСТ 2.309-73.
pub fn reference(clause: &str) -> StandardRef {
    StandardRef {
        standard: "ГОСТ 2.309".into(),
        year: 1973,
        clause: clause.into(),
        amendment: Some(3),
    }
}

/// Какой знак (п. 1.3, черт. 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// Способ обработки не установлен.
    Any,
    /// Только удалением слоя материала.
    Removal,
    /// Без удаления слоя материала.
    NoRemoval,
}

/// Что вписал конструктор.
#[derive(Debug, Clone, PartialEq)]
pub struct Roughness {
    pub sign: Sign,
    /// Параметр, например `Ra 3,2`. Пустой: знак без значения (п. 1.4).
    pub value: String,
    /// Способ обработки, например `Полировать` (п. 1.11).
    pub process: String,
    /// Знак в скобках после обозначения: «остальные поверхности» (п. 2.7).
    pub rest: bool,
}

/// Размеры знака.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    /// Высота прописных букв и она же высота `h` короткой ветви (п. 1.3: как цифры размеров).
    pub h: f64,
    /// Высота полки `H`, от 1,5 до 5 `h` (п. 1.3). На черт. 12–14 это около 2 `h`.
    pub top: f64,
    /// Основной линией, а не тонкой: знак в углу крупнее и толще (п. 2.6).
    pub thick: bool,
}

/// Знак на изображении: цифры размерных чисел 3,5 мм.
pub const ON_VIEW: Size = Size {
    h: 3.5,
    top: 7.0,
    thick: false,
};
/// Знак в правом верхнем углу, примерно в 1,5 раза крупнее (п. 2.6). Буквы 5 мм по ряду шрифта.
pub const CORNER: Size = Size {
    h: 5.0,
    top: 10.5,
    thick: true,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    /// Отрезок; последнее поле: основной линией.
    Line([f64; 2], [f64; 2], bool),
    /// Дуга против часовой стрелки; углы в радианах.
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        sweep: f64,
        thick: bool,
    },
    /// `at` это начало базовой линии.
    Text {
        at: [f64; 2],
        text: String,
        cap: f64,
    },
    /// Закрашенный треугольник (стрелка выноски).
    Fill([[f64; 2]; 3]),
}

/// Котангенс 60°: на столько ветвь уходит вбок на миллиметр высоты.
const SLOPE: f64 = 0.577_350_269_189_625_8;
/// Отступ надписи от ветви и запас полки за надписью, мм.
const PAD: f64 = 0.5;
/// Длина выноски от поверхности до полки и длина стрелки, мм.
pub const LEADER: f64 = 10.0;
const ARROW: f64 = 3.5;

/// Базовая линия значения над остриём, в долях высоты букв (черт. 12).
const BASE: f64 = 0.35;

/// Где начинается значение: правее длинной ветви на высоте верха букв.
fn value_x(size: Size) -> f64 {
    size.h * (BASE + 1.0) * SLOPE + 0.4 * size.h
}

/// Галочка без значения: две ветви и то, чем различаются знаки. `apex` это остриё.
fn check(apex: [f64; 2], size: Size, sign: Sign, pieces: &mut Vec<Piece>) {
    let Size { h, top, thick } = size;
    let [at, low] = apex;
    let short = [at - h * SLOPE, low + h];
    pieces.push(Piece::Line(short, apex, thick));
    pieces.push(Piece::Line(apex, [at + top * SLOPE, low + top], thick));
    match sign {
        Sign::Any => {}
        Sign::Removal => pieces.push(Piece::Line(short, [at + h * SLOPE, low + h], thick)),
        // Окружность, вписанная в треугольник между ветвями.
        Sign::NoRemoval => pieces.push(Piece::Arc {
            center: [at, low + h * 2.0 / 3.0],
            radius: h / 3.0,
            start: 0.0,
            sweep: std::f64::consts::TAU,
            thick,
        }),
    }
}

/// Знак с надписями. `value_mm` и `process_mm` это ширина набранных строк.
pub fn mark(roughness: &Roughness, size: Size, value_mm: f64, process_mm: f64) -> Vec<Piece> {
    let Size { h, top, thick } = size;
    let mut pieces = Vec::new();
    check([0.0, 0.0], size, roughness.sign, &mut pieces);
    let x = value_x(size);
    let wide = |text: &str, mm: f64| if text.is_empty() { 0.0 } else { mm };
    let value = wide(&roughness.value, value_mm);
    let process = wide(&roughness.process, process_mm);
    let mut end = top * SLOPE;
    if value > 0.0 {
        end = x + value;
    }
    // «(√)» стоит за значением, полка накрывает и его.
    if roughness.rest {
        end = rest_sign(end, size, &mut pieces);
    }
    let end = f64::max(end, if process > 0.0 { x + process } else { 0.0 });
    // Без надписей полка не нужна (п. 1.2).
    if value > 0.0 || process > 0.0 {
        pieces.push(Piece::Line([top * SLOPE, top], [end + PAD, top], thick));
    }
    if !roughness.value.is_empty() {
        pieces.push(Piece::Text {
            at: [x, BASE * h],
            text: roughness.value.clone(),
            cap: h,
        });
    }
    if !roughness.process.is_empty() {
        pieces.push(Piece::Text {
            at: [x, top + 1.0],
            text: roughness.process.clone(),
            cap: h,
        });
    }
    pieces
}

/// «(√)» правее значения: скобки по высоте букв, галочка как на изображении и тонкая (п. 2.7).
/// Возвращает правый край.
fn rest_sign(from: f64, size: Size, pieces: &mut Vec<Piece>) -> f64 {
    let small = ON_VIEW;
    // Дуга скобки: хорда чуть выше букв, стрела прогиба в пятую долю их высоты.
    let half = 0.6 * size.h;
    let middle = (BASE + 0.5) * size.h;
    let bow = 0.2 * size.h;
    let radius = (half * half + bow * bow) / (2.0 * bow);
    let angle = (half / radius).asin();
    let open = from + 0.4 * size.h;
    let apex = open + bow + 0.5 + small.h * SLOPE;
    let close = apex + small.top * SLOPE + 0.5;
    pieces.push(Piece::Arc {
        center: [open + radius, middle],
        radius,
        start: std::f64::consts::PI - angle,
        sweep: 2.0 * angle,
        thick: size.thick,
    });
    check([apex, (BASE - 0.2) * size.h], small, Sign::Any, pieces);
    pieces.push(Piece::Arc {
        center: [close + bow - radius, middle],
        radius,
        start: -angle,
        sweep: 2.0 * angle,
        thick: size.thick,
    });
    close + bow
}

/// Правый край и верх знака от острия, мм: чтобы поставить его в угол листа.
pub fn extent(pieces: &[Piece], value_mm: f64) -> [f64; 2] {
    let mut right = 0.0_f64;
    let mut up = 0.0_f64;
    for piece in pieces {
        let [x, y] = match piece {
            Piece::Line(a, b, _) => [a[0].max(b[0]), a[1].max(b[1])],
            // Правая скобка выпирает на середине высоты.
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
                ..
            } if *start <= 0.0 && start + sweep >= 0.0 => [center[0] + radius, center[1]],
            Piece::Arc { center, .. } => [center[0], center[1]],
            Piece::Text { at, cap, .. } => [at[0] + value_mm, at[1] + cap],
            Piece::Fill(points) => [points[0][0], points[0][1]],
        };
        right = right.max(x);
        up = up.max(y);
    }
    [right, up]
}

/// Можно ли ставить знак прямо на поверхность, повернув на `turn` градусов против часовой
/// стрелки (0: поверхность смотрит вверх). Иначе надпись читалась бы сверху, и нужна полка
/// выноски (п. 2.3, черт. 8, 9).
pub fn fits_directly(turn: f64) -> bool {
    let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
    // Черт. 8 и 9: в секторе 30° (нормаль смотрит вправо и чуть вверх) знак выносят на полку.
    turn > -60.0 && turn <= 90.5
}

/// Прямоугольник `[x0, y0, x1, y1]`, который занимают полка и знак на выноске длиной `length`,
/// от острия стрелки. Саму наклонную линию выноски он не включает: ей пересекать линии можно.
pub fn leader_box(
    roughness: &Roughness,
    turn: f64,
    length: f64,
    value_mm: f64,
    process_mm: f64,
) -> [f64; 4] {
    let angle = (turn + 90.0).to_radians();
    let knee = [angle.cos() * length, angle.sin() * length];
    let symbol = mark(roughness, ON_VIEW, value_mm, process_mm);
    let [right, up] = extent(&symbol, value_mm.max(process_mm));
    let shelf = ON_VIEW.h * SLOPE + right + 2.0;
    let end = knee[0] + if angle.cos() < -0.1 { -shelf } else { shelf };
    [knee[0].min(end), knee[1], knee[0].max(end), knee[1] + up]
}

/// Знак на полке выноски для поверхности, повёрнутой на `turn` градусов. Начало координат это
/// остриё стрелки на поверхности, сам знак не поворачивается.
pub fn on_leader(
    roughness: &Roughness,
    turn: f64,
    length: f64,
    value_mm: f64,
    process_mm: f64,
) -> Vec<Piece> {
    let angle = (turn + 90.0).to_radians();
    let normal = [angle.cos(), angle.sin()];
    let knee = [normal[0] * length, normal[1] * length];
    let side = if normal[0] < -0.1 { -1.0 } else { 1.0 };
    let symbol = mark(roughness, ON_VIEW, value_mm, process_mm);
    let [right, _] = extent(&symbol, value_mm.max(process_mm));
    let left = ON_VIEW.h * SLOPE;
    let shelf = left + right + 2.0;
    let dx = if side > 0.0 {
        knee[0] + left + 1.0
    } else {
        knee[0] - right - 1.0
    };
    let back = |along: f64, across: f64| {
        [
            normal[0] * along - normal[1] * across,
            normal[1] * along + normal[0] * across,
        ]
    };
    let mut pieces = vec![
        Piece::Fill([[0.0, 0.0], back(ARROW, 0.6), back(ARROW, -0.6)]),
        Piece::Line([0.0, 0.0], knee, false),
        Piece::Line(knee, [knee[0] + side * shelf, knee[1]], false),
    ];
    let shift = |p: [f64; 2]| [p[0] + dx, p[1] + knee[1]];
    pieces.extend(symbol.into_iter().map(|piece| match piece {
        Piece::Line(a, b, thick) => Piece::Line(shift(a), shift(b), thick),
        Piece::Arc {
            center,
            radius,
            start,
            sweep,
            thick,
        } => Piece::Arc {
            center: shift(center),
            radius,
            start,
            sweep,
            thick,
        },
        Piece::Text { at, text, cap } => Piece::Text {
            at: shift(at),
            text,
            cap,
        },
        Piece::Fill(points) => Piece::Fill(points.map(shift)),
    }));
    pieces
}
