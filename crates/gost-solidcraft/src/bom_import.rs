//! Ответы SolidCraft `assembly.bom` и `document.metadata` превращаются в [`Assembly`].
//!
//! Обозначение это `part_number`, наименование `description`. Остальное берётся из своих
//! свойств компонента (ключи на русском или английском):
//!
//! - «Раздел» (`section`): название раздела, как в ГОСТ («Детали», «Материалы»…);
//! - «Формат» (`format`), «Зона» (`zone`), «Примечание» (`note`);
//! - «Количество» (`quantity`): величина с единицей для материалов, например `0,05 кг`
//!   (SolidCraft пока не считает массу и объём в составе).
//!
//! Документы раздела «Документация» берутся из свойства изделия `ru.gost.spec`:
//! `{"documents": [{"code": "СБ", "format": "A3", "name": "Сборочный чертеж"}]}`.
//!
//! Если «Раздел» не задан, он берётся из устройства модели только там, где это видно прямо:
//! у изделия есть свой состав (сборочная единица) или это своя деталь с обозначением
//! (деталь), или это покупное изделие с названным стандартом или ТУ. О каждом таком случае
//! есть замечание. Остальные изделия остаются без раздела.

use std::collections::BTreeSet;

use gost_model::{
    Assembly, FORMAT_VERSION, Finding, Item, Properties, Quantity, Section, Severity, Usage,
};
use serde_json::Value;

/// Ключ свойства изделия с данными спецификации.
pub const PROPERTY: &str = "ru.gost.spec";

/// Документ раздела «Документация».
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// Код документа в обозначении: «СБ». Может быть пустым.
    pub code: String,
    pub format: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub assembly: Assembly,
    pub findings: Vec<Finding>,
    /// Идентификатор изделия и номер его строки в составе SolidCraft.
    pub rows: Vec<(String, u64)>,
}

fn text(value: &Value) -> Option<String> {
    let value = value.as_str()?.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Своё свойство компонента по любому из двух имён, регистр не важен.
fn property(row: &Value, keys: [&str; 2]) -> Option<String> {
    let properties = row["properties"].as_object()?;
    // Сначала первое имя: русское главнее английского.
    keys.iter().find_map(|key| {
        properties
            .iter()
            .filter(|(k, _)| k.trim().to_lowercase() == *key)
            .find_map(|(_, v)| text(v))
    })
}

fn section(title: &str) -> Option<Section> {
    use Section::*;
    [
        Documentation,
        Complexes,
        AssemblyUnits,
        Parts,
        SoftwareAndDatabases,
        StandardProducts,
        OtherProducts,
        Materials,
        Kits,
    ]
    .into_iter()
    .find(|s| s.title().to_lowercase() == title.to_lowercase())
}

/// Покупное изделие, в наименовании которого назван стандарт (п. 4.2.6) или технические
/// условия (п. 4.2.7). Остальные покупные остаются без раздела.
fn by_standard(name: &str) -> Option<Section> {
    let words: Vec<&str> = name.split_whitespace().collect();
    if words
        .iter()
        .any(|w| matches!(*w, "ГОСТ" | "ОСТ" | "СТО" | "DIN" | "ISO"))
    {
        Some(Section::StandardProducts)
    } else if words.contains(&"ТУ") {
        Some(Section::OtherProducts)
    } else {
        None
    }
}

/// Стандартное или покупное изделие по строке `assembly.bom`. Сказанный «Раздел» главнее всего;
/// без него это покупное по признаку SolidCraft или изделие со стандартом в обозначении или
/// наименовании (так приходит крепёж из библиотеки: «GOST 7798-70 M10x40»).
pub fn is_bought(row: &Value) -> bool {
    if let Some(title) = property(row, ["раздел", "section"]) {
        return matches!(
            section(&title),
            Some(Section::StandardProducts | Section::OtherProducts)
        );
    }
    row["bom_type"] == "purchased"
        || ["part_number", "description"].iter().any(|key| {
            row[*key].as_str().is_some_and(|words| {
                words
                    .split_whitespace()
                    .any(|w| matches!(w, "ГОСТ" | "GOST" | "ОСТ" | "DIN" | "ISO" | "ТУ"))
            })
        })
}

/// Наименование крепежа из библиотеки SolidCraft: у него обозначение «GOST 7798-70 M10x40»
/// и английское наименование, а в графе «Наименование» нужно «Болт М10×40 ГОСТ 7798-70»
/// (п. 4.2.6). Наименование с русскими буквами задано человеком и не меняется.
fn library_name(part_number: &str, name: &str) -> Option<String> {
    if name.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я')) {
        return None;
    }
    let mut words = part_number.splitn(3, ' ');
    let kind = match words.next()? {
        "GOST" => "ГОСТ",
        kind @ ("ISO" | "DIN") => kind,
        _ => return None,
    };
    let (number, size) = (words.next()?, words.next()?);
    let english = name.to_lowercase();
    // «Hex head bolt / screw» это болт, а «Tee nut» это гайка.
    let noun = [
        ("nut", "Гайка"),
        ("washer", "Шайба"),
        ("bolt", "Болт"),
        ("screw", "Винт"),
        ("pin", "Штифт"),
    ]
    .iter()
    .find(|(word, _)| english.split([' ', ',']).any(|w| w == *word))?
    .1;
    // У шайбы пишется диаметр резьбы без «М»: «Шайба 12.01.08кп.016» (примеры обозначения
    // в ГОСТ 11371-78 и ГОСТ 6958-78). У болтов, гаек и винтов «М» остаётся.
    let size = if noun == "Шайба" {
        size.trim_start_matches('M')
    } else {
        size
    };
    let size = size.replace('M', "М").replace('x', "×");
    Some(format!("{noun} {size} {kind} {number}"))
}

/// `0,05 кг` или `2`.
fn parse_quantity(value: &str) -> Option<Quantity> {
    let value = value.trim();
    let end = value
        .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(end);
    Some(Quantity {
        value: number.replace(',', ".").parse().ok()?,
        unit: (!unit.trim().is_empty()).then(|| unit.trim().to_owned()),
    })
}

/// Названия определений, у которых есть свой состав. `all` это `assembly.bom` со всеми
/// уровнями: строки вложенных изделий нумеруются «1.1».
fn units(all: &Value) -> BTreeSet<String> {
    let rows = all["rows"].as_array().map_or(&[][..], Vec::as_slice);
    let parents: BTreeSet<u64> = rows
        .iter()
        .filter_map(|r| r["item"].as_str()?.split('.').next()?.parse().ok())
        .collect();
    rows.iter()
        .filter(|r| r["item"].as_u64().is_some_and(|n| parents.contains(&n)))
        .filter_map(|r| text(&r["definition"]))
        .collect()
}

/// Документы из свойства изделия. `root` это ответ `document.metadata`.
pub fn documents(root: &Value) -> Vec<Document> {
    let list = root["metadata"][PROPERTY]["documents"].as_array();
    list.into_iter()
        .flatten()
        .map(|d| Document {
            code: text(&d["code"]).unwrap_or_default(),
            format: text(&d["format"]).unwrap_or_default(),
            name: text(&d["name"]).unwrap_or_default(),
        })
        .collect()
}

/// `top` и `all`: `assembly.bom` с `levels` `top` и `all`; `root`: `document.metadata`.
pub fn import(top: &Value, all: &Value, root: &Value, documents: &[Document]) -> Import {
    let designation = text(&root["properties"]["part_number"]);
    let mut findings = Vec::new();
    let mut rows = Vec::new();
    let mut items = Vec::new();
    let mut children = Vec::new();
    let units = units(all);
    // Изделия, у которых раздел определён по модели: об этом одно замечание на всех.
    let mut derived = Vec::new();
    // Крепёж из библиотеки, наименование которого составлено программой.
    let mut renamed = Vec::new();
    let note = |item: Option<&str>, message: String| Finding {
        severity: Severity::Warning,
        message,
        item: item.map(str::to_owned),
        rule: None,
    };

    if designation.is_none() {
        findings.push(note(
            None,
            "у сборки не задано обозначение: заполните свойство part_number".to_owned(),
        ));
    }
    for (n, document) in documents.iter().enumerate() {
        let id = format!("document-{n}");
        let full = match (&designation, document.code.is_empty()) {
            (Some(d), false) => Some(format!("{d} {}", document.code)),
            (d, _) => d.clone(),
        };
        children.push(Usage {
            item: id.clone(),
            quantity: None,
        });
        items.push(Item {
            id,
            properties: Properties {
                designation: full,
                name: document.name.clone(),
                section: Some(Section::Documentation),
                format: (!document.format.is_empty()).then(|| document.format.clone()),
                ..Properties::default()
            },
            children: Vec::new(),
        });
    }
    if documents.is_empty() {
        findings.push(note(
            None,
            "раздел «Документация» пуст: если есть сборочный чертёж, добавьте его в список документов"
                .to_owned(),
        ));
    }

    for row in top["rows"].as_array().into_iter().flatten() {
        let Some(number) = row["item"].as_u64() else {
            continue;
        };
        let id = format!("row-{number}");
        let definition = text(&row["definition"]).unwrap_or_default();
        let mut name = match text(&row["description"]) {
            Some(name) => name,
            None => {
                findings.push(note(
                    Some(&id),
                    format!("«{definition}»: нет наименования, взято имя компонента"),
                ));
                definition.clone()
            }
        };
        let mut part_number = text(&row["part_number"]);
        let stated = property(row, ["раздел", "section"]);
        let mut chosen = stated.as_deref().and_then(section);
        if let (Some(title), None) = (&stated, chosen) {
            findings.push(note(
                Some(&id),
                format!("«{name}»: раздела «{title}» нет в ГОСТ, проверьте написание"),
            ));
        } else if stated.is_none() {
            let library = part_number
                .as_deref()
                .and_then(|number| library_name(number, &name));
            chosen = if let Some(russian) = library {
                name = russian;
                part_number = None;
                renamed.push(name.clone());
                Some(Section::StandardProducts)
            } else if is_bought(row) {
                // Стандарт может быть назван в обозначении, а не в наименовании.
                by_standard(&name).or_else(|| part_number.as_deref().and_then(by_standard))
            } else if units.contains(&definition) {
                Some(Section::AssemblyUnits)
            } else if part_number.is_some() {
                Some(Section::Parts)
            } else {
                None
            };
            if chosen.is_some() {
                derived.push(name.clone());
            }
        }
        let count = row["count"]
            .as_f64()
            .map(|value| Quantity { value, unit: None });
        let quantity = match property(row, ["количество", "quantity"]) {
            None => count,
            Some(written) => parse_quantity(&written).or_else(|| {
                findings.push(note(
                    Some(&id),
                    format!("«{name}»: количество «{written}» не понято, нужно число и единица"),
                ));
                None
            }),
        };
        // «Default» это материал, который SolidCraft ставит, когда человек не задал своего.
        let material = text(&row["material"]).filter(|m| m != "Default");
        children.push(Usage {
            item: id.clone(),
            quantity,
        });
        rows.push((id.clone(), number));
        items.push(Item {
            id,
            properties: Properties {
                designation: part_number,
                name,
                section: chosen,
                format: property(row, ["формат", "format"]),
                zone: property(row, ["зона", "zone"]),
                note: property(row, ["примечание", "note"]),
                material,
                ..Properties::default()
            },
            children: Vec::new(),
        });
    }

    if !derived.is_empty() {
        findings.push(note(
            None,
            format!(
                "раздел определён по модели, проверьте: {}",
                derived.join(", ")
            ),
        ));
    }

    if !renamed.is_empty() {
        findings.push(note(
            None,
            format!(
                "наименование крепежа составлено по библиотеке, без класса точности и прочности, проверьте: {}",
                renamed.join(", ")
            ),
        ));
    }

    let title = text(&root["properties"]["description"]);
    items.push(Item {
        id: "root".to_owned(),
        properties: Properties {
            designation,
            name: title.unwrap_or_default(),
            section: Some(Section::AssemblyUnits),
            ..Properties::default()
        },
        children,
    });
    Import {
        assembly: Assembly {
            format_version: FORMAT_VERSION,
            root: "root".to_owned(),
            items,
        },
        findings,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::{is_bought, library_name};
    use serde_json::json;

    #[test]
    fn library_fasteners_get_russian_names() {
        let name = library_name("GOST 7798-70 M10x40", "Hex head bolt M10x40");
        assert_eq!(name.as_deref(), Some("Болт М10×40 ГОСТ 7798-70"));
        let name = library_name("ISO 4032 M8", "Hex nut M8");
        assert_eq!(name.as_deref(), Some("Гайка М8 ISO 4032"));
        let name = library_name("GOST 11371-78 M10", "Plain washer, product grade A M10");
        assert_eq!(name.as_deref(), Some("Шайба 10 ГОСТ 11371-78"));
        assert_eq!(library_name("GOST 7798-70 M10x40", "Болт особый"), None);
        assert_eq!(library_name("АБВГ.001", "Plate"), None);
    }

    #[test]
    fn bought_parts_are_told_from_own_ones() {
        let bolt = json!({"part_number": "GOST 7798-70 M10x40", "bom_type": "normal"});
        let bought = json!({"bom_type": "purchased"});
        let plate = json!({"part_number": "АБВГ.001", "bom_type": "normal"});
        // Свой раздел главнее обозначения со стандартом.
        let own = json!({"part_number": "ISO 1", "properties": {"Раздел": "Детали"}});
        assert!(is_bought(&bolt) && is_bought(&bought));
        assert!(!is_bought(&plate) && !is_bought(&own));
    }
}
