//! Таблицы данных из папки `data/`: материалы и крепёж.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Source;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// Латиницей, уникальный: «steel-45».
    pub id: String,
    /// Как пишется в документах: «Сталь 45 ГОСТ 1050-2013».
    pub designation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density_kg_m3: Option<f64>,
    pub source: Source,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Materials {
    #[serde(default)]
    pub material: Vec<Material>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fastener {
    /// Латиницей, уникальный: «iso4762-m6x20».
    pub id: String,
    /// Наименование для спецификации.
    pub name: String,
    /// Размеры в миллиметрах по обозначениям стандарта: d, dk, k, s, l.
    pub dimensions_mm: BTreeMap<String, f64>,
    pub source: Source,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fasteners {
    #[serde(default)]
    pub fastener: Vec<Fastener>,
}
