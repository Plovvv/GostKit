//! Подпись отверстия на полке линии-выноски: что над полкой и что под ней.
//!
//! Запись «М6» / «2 отв.», «Ø5/Ø11×90°». Чисел, которых нет в модели, подпись не придумывает.

/// Резьба отверстия, как её называет модель.
#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    /// Обозначение без поля допуска, например `M6` или `M8x1`.
    pub designation: String,
    /// Поле допуска, если задано в модели.
    pub class: Option<String>,
    pub left: bool,
}

/// Отверстие: всё, что попадает в подпись. Размеры в миллиметрах.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub diameter: f64,
    /// Глубина глухого отверстия.
    pub blind_depth: Option<f64>,
    pub thread: Option<Thread>,
    /// Цековка: диаметр и глубина.
    pub counterbore: Option<(f64, f64)>,
    /// Зенковка: диаметр и угол.
    pub countersink: Option<(f64, f64)>,
}

/// Число с запятой, не больше двух знаков, без лишних нулей.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

impl Hole {
    /// Запись над полкой.
    pub fn above(&self) -> String {
        let mut text = match &self.thread {
            Some(thread) => {
                let mut text = thread.designation.replace('x', "×").replace('.', ",");
                if thread.left {
                    text.push_str("LH");
                }
                if let Some(class) = &thread.class {
                    text.push('-');
                    text.push_str(class);
                }
                text
            }
            None => format!("Ø{}", number(self.diameter)),
        };
        if let Some((diameter, depth)) = self.counterbore {
            text += &format!("/Ø{}×{}", number(diameter), number(depth));
        } else if let Some((diameter, angle)) = self.countersink {
            text += &format!("/Ø{}×{}°", number(diameter), number(angle));
        } else if let (None, Some(depth)) = (&self.thread, self.blind_depth) {
            text += &format!("×{}", number(depth));
        }
        text
    }

    /// Запись под полкой: только когда одинаковых отверстий больше одного.
    pub fn below(count: usize) -> Option<String> {
        (count > 1).then(|| format!("{count} отв."))
    }

    /// Наибольший диаметр на входе: по этой кромке ставится стрелка.
    pub fn mouth(&self) -> f64 {
        self.counterbore
            .or(self.countersink)
            .map_or(self.diameter, |(diameter, _)| diameter)
    }
}
