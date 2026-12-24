//! Типовой текст пунктов технических требований: общепринятые формулировки и правки человека.
//!
//! Хранится не весь список, а только отличия от встроенного: так новые фразы из обновления
//! появляются, а свои и изменённые не теряются.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Встроенные фразы. Пункты, для которых в окне есть свои галочки, здесь не повторяются.
pub const STANDARD: [&str; 14] = [
    "Размеры обеспечиваются инструментом.",
    "Неуказанные предельные отклонения размеров: отверстий H14, валов h14, остальных ±IT14/2.",
    "Общие допуски по ГОСТ 30893.2-mK.",
    "Неуказанные фаски 1×45°.",
    "Неуказанные литейные радиусы 3 мм.",
    "Окалину удалить.",
    "Сварные швы по ГОСТ 5264-80.",
    "Сварные швы зачистить.",
    "Допускается замена материала на другой с механическими свойствами не ниже указанного.",
    "Покрытие: Хим.Окс.прм.",
    "Покрытие: Ц9.хр.",
    "Покрытие: Ан.Окс.нхр.",
    "Резьбовые поверхности предохранить от окрашивания.",
    "Маркировать обозначение на бирке.",
];

/// Больше фраз выпадающий список SolidCraft не показывает (один вариант занят пустым).
const LIMIT: usize = 255;

/// Отличия от встроенного списка.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phrases {
    /// Встроенная фраза и чем она заменена; `None` значит удалена.
    pub changed: BTreeMap<String, Option<String>>,
    /// Добавленные человеком, в порядке добавления.
    pub added: Vec<String>,
}

impl Phrases {
    /// Что показывать: встроенные с правками, затем свои.
    pub fn list(&self) -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        let standard = STANDARD.iter().filter_map(|&phrase| {
            self.changed
                .get(phrase)
                .cloned()
                .unwrap_or_else(|| Some(phrase.to_string()))
        });
        for phrase in standard.chain(self.added.iter().cloned()) {
            if !list.contains(&phrase) && list.len() < LIMIT {
                list.push(phrase);
            }
        }
        list
    }

    /// Добавляет фразу. `false`, если она пустая или уже есть.
    pub fn add(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || self.list().iter().any(|p| p == text) {
            return false;
        }
        // Удалённая встроенная фраза возвращается на своё место.
        if self.changed.get(text) == Some(&None) {
            self.changed.remove(text);
        } else {
            self.added.push(text.to_string());
        }
        true
    }

    /// Заменяет фразу `old` на `new`, `None` удаляет. `false`, если такой фразы нет.
    pub fn set(&mut self, old: &str, new: Option<&str>) -> bool {
        let new = new.map(str::trim).filter(|t| !t.is_empty());
        if let Some(i) = self.added.iter().position(|p| p == old) {
            match new {
                Some(new) => self.added[i] = new.to_string(),
                None => {
                    self.added.remove(i);
                }
            }
            return true;
        }
        let standard = STANDARD
            .iter()
            .find(|&&s| match self.changed.get(s) {
                Some(now) => now.as_deref() == Some(old),
                None => s == old,
            })
            .copied();
        let Some(standard) = standard else {
            return false;
        };
        if new == Some(standard) {
            self.changed.remove(standard);
        } else {
            self.changed
                .insert(standard.to_string(), new.map(str::to_string));
        }
        true
    }
}
