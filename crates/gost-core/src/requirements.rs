//! Технические требования на чертеже: ГОСТ Р 2.316-2023.
//!
//! Пункты нумеруются сквозной нумерацией, каждый с новой строки (6.6), однородные стоят рядом:
//! материал и термообработка, размеры и отклонения, поверхности и покрытие (6.5). Заголовок не
//! пишется, пока на листе нет технической характеристики (6.9).

/// Что выбрано в окне. Пустая строка и `false` означают «пункта нет».
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Requirements {
    pub hardness: String,
    pub reference_sizes: bool,
    /// Справочный размер на листе один: пункт пишется в единственном числе.
    pub single_reference: bool,
    pub sizes_from_model: bool,
    /// Квалитет неуказанных отклонений: «14», «12», «m» (ГОСТ 30893.1) или пусто.
    pub tolerances: String,
    /// Неуказанные радиусы скруглений, мм.
    pub radius: String,
    pub through_holes: bool,
    pub sharp_edges: bool,
    pub coating: String,
    /// Свои пункты, в конце списка в том же порядке.
    pub custom: Vec<String>,
}

/// Неразрывный пробел: номер не отрывается от первого слова, число от единицы.
const NB: char = '\u{a0}';

fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?', ':', ';']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

fn tolerances(grade: &str) -> Option<String> {
    match grade {
        "14" | "12" => Some(format!(
            "Неуказанные предельные отклонения размеров H{grade}, h{grade}, ±IT{grade}/2."
        )),
        "m" => Some("Общие допуски по ГОСТ 30893.1-m.".to_string()),
        _ => None,
    }
}

impl Requirements {
    /// Пункты по порядку, без номеров.
    pub fn items(&self) -> Vec<String> {
        let mut items = Vec::new();
        if !self.hardness.trim().is_empty() {
            items.push(sentence(&self.hardness));
        }
        if self.reference_sizes {
            let word = if self.single_reference {
                "Размер"
            } else {
                "Размеры"
            };
            items.push(format!("*{NB}{word} для справок."));
        }
        if self.sizes_from_model {
            items.push("Неуказанные размеры в соответствии с 3D-моделью.".to_string());
        }
        items.extend(tolerances(&self.tolerances));
        let radius = self.radius.trim().trim_end_matches("мм").trim();
        if !radius.is_empty() {
            items.push(format!("Неуказанные радиусы скруглений {radius}{NB}мм."));
        }
        if self.through_holes {
            items.push("Все отверстия сквозные.".to_string());
        }
        if self.sharp_edges {
            items.push("Острые кромки притупить, заусенцы удалить.".to_string());
        }
        if !self.coating.trim().is_empty() {
            items.push(format!("Покрытие: {}", sentence(&self.coating)));
        }
        items.extend(
            self.custom
                .iter()
                .filter(|text| !text.trim().is_empty())
                .map(|text| sentence(text)),
        );
        items
    }

    /// Готовый текст: по пункту в строке, с номером без точки. `None`, если пунктов нет.
    pub fn text(&self) -> Option<String> {
        let lines: Vec<String> = self
            .items()
            .iter()
            .enumerate()
            .map(|(i, item)| format!("{}{NB}{item}", i + 1))
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_reference_size_is_written_in_singular() {
        let mut chosen = Requirements {
            reference_sizes: true,
            ..Requirements::default()
        };
        assert_eq!(chosen.items(), ["*\u{a0}Размеры для справок."]);
        chosen.single_reference = true;
        assert_eq!(chosen.items(), ["*\u{a0}Размер для справок."]);
    }
}
