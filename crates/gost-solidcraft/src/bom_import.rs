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

use std::collections::{BTreeMap, BTreeSet};

use gost_core::documents::{Purchase, SpecRef};
use gost_core::spec::natural;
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

/// Слова исходной строки с их местом в ней.
fn words_with_places(text: &str) -> Vec<(usize, usize, &str)> {
    let mut words = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(from) = start.take() {
                words.push((from, at, &text[from..at]));
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    if let Some(from) = start {
        words.push((from, text.len(), &text[from..]));
    }
    words
}

/// Наименование без стандарта и сам стандарт: «Болт М10 ГОСТ 7798-70» ->
/// («Болт М10», «ГОСТ 7798-70»).
fn split_standard(text: &str) -> (String, Option<String>) {
    let words = words_with_places(text);
    let Some(index) = words.iter().position(|(_, _, word)| {
        matches!(
            word.to_uppercase().as_str(),
            "ГОСТ" | "ОСТ" | "СТО" | "ISO" | "DIN" | "ТУ" | "GOST"
        )
    }) else {
        return (text.trim().to_owned(), None);
    };
    let (start, mut end, marker) = words[index];
    let mut next = index + 1;
    if marker.eq_ignore_ascii_case("ГОСТ")
        && let Some(&(_, after, word)) = words.get(next)
        && word.eq_ignore_ascii_case("Р")
    {
        end = after;
        next += 1;
    }
    while let Some(&(_, after, word)) = words.get(next) {
        if word.starts_with(|c: char| c.is_ascii_digit()) {
            end = after;
            next += 1;
        } else {
            break;
        }
    }
    let name = text[..start].trim().to_owned();
    let mut document = text[start..end]
        .trim_end_matches([',', '.', ';'])
        .to_owned();
    if document.starts_with("GOST") {
        document.replace_range(..4, "ГОСТ");
    }
    (name, Some(document))
}

/// Строка `assembly.bom` с `levels: "all"`.
struct BomRow<'a> {
    key: String,
    parent: Option<String>,
    row: &'a Value,
    count: f64,
    each: Option<f64>,
    part_number: Option<String>,
}

/// Сколько изделий идёт на головное изделие: `count` верхнего уровня и `each` всех предков.
fn quantity(nodes: &[BomRow], by_key: &BTreeMap<String, usize>, start: usize) -> f64 {
    let mut path = Vec::new();
    let mut current = Some(start);
    while let Some(index) = current {
        path.push(index);
        current = nodes[index]
            .parent
            .as_ref()
            .and_then(|parent| by_key.get(parent).copied());
    }
    path.reverse();
    let mut value = path.first().map_or(0.0, |&index| nodes[index].count);
    for &index in path.iter().skip(1) {
        value *= nodes[index].each.unwrap_or(1.0);
    }
    value
}

/// Есть ли выше строка, которую уже взяли в ведомость: её содержимое не перечисляется.
fn included_ancestor(
    nodes: &[BomRow],
    by_key: &BTreeMap<String, usize>,
    included: &BTreeSet<usize>,
    start: usize,
) -> bool {
    let mut current = Some(start);
    while let Some(index) = current {
        if included.contains(&index) {
            return true;
        }
        current = nodes[index]
            .parent
            .as_ref()
            .and_then(|parent| by_key.get(parent).copied());
    }
    false
}

/// Строки `assembly.bom` со всеми уровнями и их места в списке.
fn nodes(all: &Value) -> (Vec<BomRow<'_>>, BTreeMap<String, usize>) {
    let mut nodes = Vec::new();
    for row in all["rows"].as_array().into_iter().flatten() {
        let key = match &row["item"] {
            Value::Number(number) => number.to_string(),
            Value::String(text) if !text.trim().is_empty() => text.trim().to_owned(),
            _ => continue,
        };
        let parent = key.rsplit_once('.').map(|(parent, _)| parent.to_owned());
        nodes.push(BomRow {
            key,
            parent,
            row,
            count: row["count"].as_f64().unwrap_or(0.0),
            each: row["each"].as_f64(),
            part_number: text(&row["part_number"]),
        });
    }
    let by_key: BTreeMap<String, usize> = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.key.clone(), index))
        .collect();
    (nodes, by_key)
}

/// Покупные изделия из `assembly.bom` со всеми уровнями.
pub fn purchases(all: &Value, root: &Value) -> (Vec<Purchase>, Vec<Finding>) {
    let (nodes, by_key) = nodes(all);
    // Родители раньше детей.
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by_key(|&index| nodes[index].key.matches('.').count());
    let mut included = BTreeSet::new();
    for index in order {
        if nodes[index].parent.as_ref().is_some_and(|parent| {
            by_key
                .get(parent)
                .is_some_and(|&at| included_ancestor(&nodes, &by_key, &included, at))
        }) {
            continue;
        }
        if is_bought(nodes[index].row) {
            included.insert(index);
        }
    }

    let mut items = Vec::new();
    let mut findings = Vec::new();
    let root_designation = text(&root["properties"]["part_number"]);
    for (index, node) in nodes.iter().enumerate() {
        if !included.contains(&index) {
            continue;
        }
        let description = text(&node.row["description"]).unwrap_or_default();
        let definition = text(&node.row["definition"]).unwrap_or_default();
        let source = node
            .part_number
            .as_deref()
            .and_then(|number| library_name(number, &description))
            .unwrap_or_else(|| description.clone());
        let (mut name, document) = split_standard(&source);
        if name.is_empty() {
            name = split_standard(&description).0;
        }
        let document = document
            .or_else(|| {
                node.part_number
                    .as_deref()
                    .and_then(|number| split_standard(number).1)
            })
            .unwrap_or_default();
        let parent = match &node.parent {
            Some(parent) => by_key
                .get(parent)
                .and_then(|&at| nodes[at].part_number.clone()),
            None => root_designation.clone(),
        }
        .unwrap_or_default();
        let label = match (name.is_empty(), definition.is_empty()) {
            (false, _) => name.clone(),
            (true, false) => definition.clone(),
            (true, true) => node.key.clone(),
        };
        // Как в спецификации: без наименования в графу идёт имя компонента, с замечанием.
        if name.is_empty() {
            name.clone_from(&definition);
            let taken = if name.is_empty() {
                ""
            } else {
                ", взято имя компонента"
            };
            findings.push(Finding {
                severity: Severity::Warning,
                message: format!("«{label}»: нет наименования{taken}"),
                item: None,
                rule: None,
            });
        }
        if parent.is_empty() {
            findings.push(Finding {
                severity: Severity::Warning,
                message: format!("«{label}»: у родителя нет обозначения"),
                item: None,
                rule: None,
            });
        }
        let unit = property(node.row, ["количество", "quantity"])
            .and_then(|written| parse_quantity(&written))
            .and_then(|quantity| quantity.unit);
        items.push(Purchase {
            name,
            document,
            code: property(node.row, ["код продукции", "code"]).unwrap_or_default(),
            supplier: property(node.row, ["поставщик", "supplier"]).unwrap_or_default(),
            parent,
            quantity: quantity(&nodes, &by_key, index),
            unit,
        });
    }
    (items, findings)
}

/// Сборочные единицы и то, куда они входят, по `assembly.bom` со всеми уровнями.
pub fn specifications(all: &Value, _root: &Value) -> Vec<SpecRef> {
    let (nodes, by_key) = nodes(all);
    // Строка, у которой есть вложенные строки, это сборочная единица.
    let mut parents = BTreeSet::new();
    for node in &nodes {
        if let Some(parent) = &node.parent {
            parents.insert(parent.clone());
        }
    }
    let mut items: Vec<SpecRef> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let stated = property(node.row, ["раздел", "section"]).and_then(|title| section(&title));
        if !parents.contains(&node.key) && stated != Some(Section::AssemblyUnits) {
            continue;
        }
        let designation = node.part_number.clone().unwrap_or_default();
        let name = text(&node.row["description"])
            .or_else(|| text(&node.row["definition"]))
            .unwrap_or_default();
        // Непосредственно в головное изделие: «куда входит» не заполняется.
        let parent = node
            .parent
            .as_ref()
            .and_then(|parent| by_key.get(parent))
            .and_then(|&at| nodes[at].part_number.clone())
            .unwrap_or_default();
        let per_parent = if node.parent.is_some() {
            node.each.unwrap_or(node.count)
        } else {
            node.count
        };
        let total = quantity(&nodes, &by_key, index);
        match items
            .iter_mut()
            .find(|item| item.designation == designation && item.parent == parent)
        {
            Some(item) => {
                item.per_parent += per_parent;
                item.total += total;
            }
            None => items.push(SpecRef {
                designation,
                name,
                parent,
                per_parent,
                total,
            }),
        }
    }
    items
}

/// Обозначения ссылочных документов из наименований, описаний и материала всех строк.
pub fn referenced_documents(all: &Value, _root: &Value) -> Vec<String> {
    let mut found = BTreeSet::new();
    for row in all["rows"].as_array().into_iter().flatten() {
        for key in ["name", "definition", "description", "material"] {
            let Some(value) = text(&row[key]) else {
                continue;
            };
            let Some(document) = split_standard(&value).1 else {
                continue;
            };
            let upper = document.to_uppercase();
            if ["ГОСТ", "ОСТ", "СТО", "ТУ"]
                .iter()
                .any(|marker| upper.starts_with(marker))
            {
                found.insert(document);
            }
        }
    }
    let mut list: Vec<String> = found.into_iter().collect();
    list.sort_by(|a, b| natural(a, b));
    list
}

/// Все обозначения ОСТ, СТО, ТУ и ГОСТ в свободном тексте (надписи на чертежах, технические
/// требования). Без цифр обозначением не считается.
pub fn standards_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines() {
        for (start, _, word) in words_with_places(line) {
            if !matches!(word.to_uppercase().as_str(), "ГОСТ" | "ОСТ" | "СТО" | "ТУ") {
                continue;
            }
            let Some(document) = split_standard(&line[start..]).1 else {
                continue;
            };
            let document = document.trim_end_matches(['.', ',', ';', ':', ')']);
            if document.chars().any(|c| c.is_ascii_digit()) {
                found.push(document.to_owned());
            }
        }
    }
    found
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
    #[test]
    fn standards_in_free_text() {
        let text = "1 Покрытие по ОСТ 1 90002-86.\n2 Маркировать по ГОСТ Р 2.314-2024; ТУ 6-10-1234-77, ГОСТ без номера";
        assert_eq!(
            super::standards_in(text),
            ["ОСТ 1 90002-86", "ГОСТ Р 2.314-2024", "ТУ 6-10-1234-77"]
        );
    }

    use super::{is_bought, library_name, purchases, referenced_documents, specifications};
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

    #[test]
    fn purchases_multiply_each_on_nested_assembly() {
        let all = json!({"rows": [
            {"item": 1, "definition": "Узел", "description": "Узел", "part_number": "А.1",
             "bom_type": "normal", "count": 2, "material": "Default",
             "properties": {"Раздел": "Сборочные единицы"}},
            {"item": "1.1", "definition": "Подсборка", "description": "Подсборка",
             "part_number": "А.2", "bom_type": "normal", "count": 6, "each": 3,
             "material": "Default"},
            {"item": "1.1.1", "definition": "Болт", "description": "Болт М10×40 ГОСТ 7798-70",
             "part_number": "GOST 7798-70 M10x40", "bom_type": "purchased", "count": 24,
             "each": 4, "material": "Default"},
            {"item": 2, "definition": "Гайка", "description": "Гайка М8 ISO 4032",
             "part_number": "ISO 4032 M8", "bom_type": "purchased", "count": 5,
             "material": "Default", "properties": {"Поставщик": "Завод",
             "Код продукции": "123", "Количество": "5 шт"}},
        ]});
        let root = json!({"properties": {"part_number": "А.000"}});
        let (items, findings) = purchases(&all, &root);
        assert!(findings.is_empty());
        assert_eq!(items.len(), 2);
        let Some(bolt) = items.iter().find(|p| p.document == "ГОСТ 7798-70") else {
            return;
        };
        assert_eq!(bolt.name, "Болт М10×40");
        assert_eq!(bolt.parent, "А.2");
        assert_eq!(bolt.quantity, 24.0);
        let Some(nut) = items.iter().find(|p| p.document == "ISO 4032") else {
            return;
        };
        assert_eq!(nut.name, "Гайка М8");
        assert_eq!(nut.parent, "А.000");
        assert_eq!(nut.quantity, 5.0);
        assert_eq!((nut.supplier.as_str(), nut.code.as_str()), ("Завод", "123"));
        assert_eq!(nut.unit.as_deref(), Some("шт"));
    }

    #[test]
    fn purchases_take_library_fastener_name_and_standard() {
        let all = json!({"rows": [
            {"item": 1, "definition": "Bolt", "description": "Hex head bolt M10x40",
             "part_number": "GOST 7798-70 M10x40", "bom_type": "normal", "count": 4,
             "material": "Default", "properties": {"Раздел": "Стандартные изделия"}},
        ]});
        let (items, findings) = purchases(&all, &json!({"properties": {"part_number": "А.000"}}));
        assert!(findings.is_empty());
        let Some(item) = items.first() else {
            return;
        };
        assert_eq!(item.name, "Болт М10×40");
        assert_eq!(item.document, "ГОСТ 7798-70");
        assert_eq!(item.quantity, 4.0);
        assert_eq!(item.parent, "А.000");
    }

    #[test]
    fn purchases_warn_about_missing_name_and_parent() {
        let all = json!({"rows": [
            {"item": 1, "definition": "Болт", "description": "", "part_number": "",
             "bom_type": "purchased", "count": 1, "material": "Default", "properties": {}},
        ]});
        let (items, findings) = purchases(&all, &json!({"properties": {}}));
        assert_eq!(items.len(), 1);
        assert_eq!(items.first().map(|item| item.name.as_str()), Some("Болт"));
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("взято имя компонента"))
        );
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("у родителя нет обозначения"))
        );
        assert!(
            findings
                .iter()
                .all(|f| f.severity == gost_model::Severity::Warning)
        );
    }

    #[test]
    fn specifications_take_assembly_units_with_their_parents() {
        let all = json!({"rows": [
            {"item": 1, "definition": "Узел", "description": "Узел", "part_number": "А.1",
             "count": 2, "material": "Default"},
            {"item": "1.1", "definition": "Подсборка", "description": "Подсборка",
             "part_number": "А.2", "count": 6, "each": 3, "material": "Default"},
            {"item": "1.1.1", "definition": "Болт", "description": "Болт М10×40",
             "part_number": "Б.1", "count": 24, "each": 4, "material": "Default"},
            {"item": 2, "definition": "Деталь", "description": "Плата",
             "part_number": "В.1", "count": 5, "material": "Default"},
            {"item": 3, "definition": "Узел без вложений", "description": "Узел без вложений",
             "part_number": "Г.1", "count": 1, "material": "Default",
             "properties": {"Раздел": "Сборочные единицы"}},
        ]});
        let items = specifications(&all, &json!({"properties": {"part_number": "А.000"}}));
        assert_eq!(items.len(), 3);
        let find = |designation: &str| items.iter().find(|item| item.designation == designation);
        let (Some(root), Some(nested), Some(stated)) = (find("А.1"), find("А.2"), find("Г.1"))
        else {
            return;
        };
        assert_eq!(
            (root.parent.as_str(), root.per_parent, root.total),
            ("", 2.0, 2.0)
        );
        assert_eq!(
            (nested.parent.as_str(), nested.per_parent, nested.total),
            ("А.1", 3.0, 6.0)
        );
        assert_eq!(
            (stated.parent.as_str(), stated.per_parent, stated.total),
            ("", 1.0, 1.0)
        );
        assert!(find("Б.1").is_none() && find("В.1").is_none());
    }

    #[test]
    fn referenced_documents_come_from_names_descriptions_and_material() {
        let all = json!({"rows": [
            {"item": 1, "description": "Болт М6×20 ГОСТ 7798-70",
             "material": "Сталь 45 ГОСТ 1050-2013"},
            {"item": 2, "description": "Двигатель АИР56 ТУ 3321-001-00000000"},
            {"item": 3, "description": "Без документа", "material": "Default"},
            {"item": 4, "name": "Плита ОСТ 1.2-3", "description": "Плита"},
            {"item": 5, "description": "Шайба DIN 125"},
            {"item": 6, "description": "Болт М6×20 ГОСТ 7798-70"},
        ]});
        let found = referenced_documents(&all, &json!({"properties": {}}));
        assert_eq!(
            found,
            vec![
                "ГОСТ 1050-2013",
                "ГОСТ 7798-70",
                "ОСТ 1.2-3",
                "ТУ 3321-001-00000000",
            ]
        );
    }
}
