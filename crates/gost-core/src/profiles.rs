//! Сортамент и запись материала заготовки дробью:
//! «Лист 4 ГОСТ 21631-2023 / Д16 ГОСТ 4784-2019».

use gost_model::{Material, Source};
use serde::{Deserialize, Serialize};

/// Ряд размеров по одному стандарту на сортамент.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Латиницей, уникальный: «sheet-gost19903».
    pub id: String,
    /// Слово перед размером: «Лист», «Круг», «Пруток».
    pub name: String,
    /// Толщины или диаметры в миллиметрах.
    pub sizes_mm: Vec<f64>,
    pub source: Source,
}

/// Таблица из `data/profiles.toml`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profiles {
    #[serde(default)]
    pub profile: Vec<Profile>,
}

impl Profile {
    /// Запись «сортамент / марка»: числитель и знаменатель разделены « / ».
    /// `None`, если такого размера нет в ряду.
    pub fn designation(&self, size_mm: f64, material: &Material) -> Option<String> {
        if !self.sizes_mm.iter().any(|s| (s - size_mm).abs() < 1e-6) {
            return None;
        }
        let size = size_mm.to_string().replace('.', ",");
        let reference = &self.source.reference;
        Some(format!(
            "{} {size} {}-{} / {}",
            self.name, reference.standard, reference.year, material.designation
        ))
    }
}
