use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{Finding, Severity};

/// Версия формата файла. Растёт при несовместимом изменении.
pub const FORMAT_VERSION: u32 = 1;

/// Раздел спецификации. Порядок вариантов задаёт порядок разделов:
/// ГОСТ Р 2.106-2019 с изменением 1, п. 4.2.3. «Иные разделы», разрешённые тем же
/// пунктом, пока не поддерживаются.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Documentation,
    Complexes,
    AssemblyUnits,
    Parts,
    SoftwareAndDatabases,
    StandardProducts,
    OtherProducts,
    Materials,
    Kits,
}

impl Section {
    /// Заголовок раздела, как в стандарте.
    pub fn title(self) -> &'static str {
        match self {
            Self::Documentation => "Документация",
            Self::Complexes => "Комплексы",
            Self::AssemblyUnits => "Сборочные единицы",
            Self::Parts => "Детали",
            Self::SoftwareAndDatabases => "Программные изделия и базы данных",
            Self::StandardProducts => "Стандартные изделия",
            Self::OtherProducts => "Прочие изделия",
            Self::Materials => "Материалы",
            Self::Kits => "Комплекты",
        }
    }
}

/// Свойства изделия, документа или материала. Названия следуют графам спецификации
/// (ГОСТ Р 2.106-2019 с изменением 1, п. 4.2.17).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Properties {
    /// «Обозначение». У стандартных изделий и материалов обычно пусто.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub designation: Option<String>,
    /// «Наименование».
    pub name: String,
    /// Раздел спецификации. `None`: не задан, надо спросить человека.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
    /// «Формат» чертежа: «A4», «A3», «БЧ».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// «Зона».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// «Примечание».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Материал детали, как он пишется в документах.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Масса одной штуки в граммах.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mass_g: Option<f64>,
    /// Прочие свойства из САПР, без толкования.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

/// «Кол.»: штуки (без единицы) или величина с единицей («кг», «м»).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quantity {
    pub value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// Вхождение изделия в состав другого.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    /// [`Item::id`] того, что входит.
    pub item: String,
    /// `None` для документов: у них графа «Кол.» не заполняется.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<Quantity>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Ключ внутри файла. В документы не печатается.
    pub id: String,
    pub properties: Properties,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Usage>,
}

/// Изделие вместе со всем составом. Одно изделие описано один раз, сколько бы раз
/// оно ни входило.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assembly {
    pub format_version: u32,
    /// [`Item::id`] изделия, на которое делается спецификация.
    pub root: String,
    pub items: Vec<Item>,
}

impl Assembly {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    /// Проверяет, что данные связны. Оформление по ГОСТ проверяет `gost-core`.
    pub fn validate(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        let mut error = |item: Option<&str>, message: String| {
            findings.push(Finding {
                severity: Severity::Error,
                message,
                item: item.map(str::to_owned),
                rule: None,
            });
        };
        if self.format_version != FORMAT_VERSION {
            error(
                None,
                format!(
                    "версия формата {} не поддерживается, нужна {FORMAT_VERSION}",
                    self.format_version
                ),
            );
        }
        let mut ids = BTreeSet::new();
        for item in &self.items {
            if !ids.insert(item.id.as_str()) {
                error(
                    Some(&item.id),
                    format!("идентификатор «{}» повторяется", item.id),
                );
            }
        }
        if !ids.contains(self.root.as_str()) {
            error(None, format!("головное изделие «{}» не описано", self.root));
        }
        for item in &self.items {
            if item.properties.name.trim().is_empty() {
                error(Some(&item.id), "не заполнено наименование".to_owned());
            }
            for usage in &item.children {
                if !ids.contains(usage.item.as_str()) {
                    error(
                        Some(&item.id),
                        format!("в составе есть неописанное изделие «{}»", usage.item),
                    );
                }
                if usage
                    .quantity
                    .as_ref()
                    .is_some_and(|q| !(q.value.is_finite() && q.value > 0.0))
                {
                    error(
                        Some(&item.id),
                        format!("количество «{}» должно быть больше нуля", usage.item),
                    );
                }
            }
        }
        for id in self.cycles() {
            error(Some(id), "изделие входит само в себя".to_owned());
        }
        findings
    }

    /// Изделия, замыкающие цикл в составе. Обход без рекурсии: вход может быть любым.
    fn cycles(&self) -> BTreeSet<&str> {
        let children: BTreeMap<&str, &[Usage]> = self
            .items
            .iter()
            .map(|i| (i.id.as_str(), i.children.as_slice()))
            .collect();
        let mut done = BTreeSet::new();
        let mut found = BTreeSet::new();
        for start in children.keys() {
            let mut path = BTreeSet::new();
            let mut stack = vec![(*start, false)];
            while let Some((id, leaving)) = stack.pop() {
                if leaving {
                    path.remove(id);
                    done.insert(id);
                } else if path.contains(id) {
                    found.insert(id);
                } else if !done.contains(id) {
                    path.insert(id);
                    stack.push((id, true));
                    stack.extend(
                        children
                            .get(id)
                            .into_iter()
                            .flat_map(|c| c.iter())
                            .map(|u| (u.item.as_str(), false)),
                    );
                }
            }
        }
        found
    }
}
