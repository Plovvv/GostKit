//!
//! Всё по ГОСТ Р 2.106-2019 с изменением 1. Модуль не угадывает: чего нет в данных,
//! то остаётся пустым и попадает в замечания.

use std::cmp::Ordering;

use gost_model::{Assembly, Finding, Item, Quantity, Section, Severity, StandardRef};

/// Заголовок изделий, у которых раздел не задан. Это пометка для человека, не раздел ГОСТ.
pub const NO_SECTION: &str = "Раздел не задан";

/// Строка спецификации: графы из п. 4.2.17.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// [`Item::id`] изделия.
    pub item: String,
    pub format: String,
    pub zone: String,
    pub position: Option<u32>,
    pub designation: String,
    pub name: String,
    pub quantity: String,
    pub note: String,
}

/// Раздел с его строками. `section == None`: раздел не задан.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub section: Option<Section>,
    pub rows: Vec<Row>,
}

impl Group {
    pub fn title(&self) -> &'static str {
        self.section.map_or(NO_SECTION, Section::title)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    pub groups: Vec<Group>,
    pub findings: Vec<Finding>,
}

/// Пункт ГОСТ Р 2.106-2019 (изм. 1).
pub fn reference(clause: &str) -> StandardRef {
    StandardRef {
        standard: "ГОСТ Р 2.106".into(),
        year: 2019,
        clause: clause.into(),
        amendment: Some(1),
    }
}

/// Нужна ли графа в разделе (таблица 4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Required,
    Optional,
    Blank,
}

/// Графы «Формат», «Обозначение», «Кол.» по таблице 4.1.
fn columns(section: Section) -> (Use, Use, Use) {
    use Section::*;
    use Use::{Blank, Optional, Required};
    match section {
        Documentation => (Required, Required, Blank),
        Complexes | AssemblyUnits | Parts | Kits => (Required, Required, Required),
        SoftwareAndDatabases => (Blank, Optional, Optional),
        StandardProducts => (Optional, Optional, Required),
        OtherProducts => (Blank, Blank, Optional),
        Materials => (Blank, Blank, Required),
    }
}

/// Число для документа: запятая, без лишних нулей.
pub fn number(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.replace('.', ",")
}

/// Сравнение «по алфавиту и возрастанию цифр» (п. 4.2.5): числа сравниваются как числа,
/// дробные тоже («М2», «М2,5», «М3»).
pub fn natural(a: &str, b: &str) -> Ordering {
    // Кусок: текст, затем целая часть числа (плюс один, ноль значит «числа нет») и дробная.
    let key = |s: &str| {
        let mut parts: Vec<(String, u128, String)> = Vec::new();
        let mut text = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            let Some(first) = c.to_digit(10) else {
                text.extend(c.to_lowercase().map(|c| if c == 'ё' { 'е' } else { c }));
                continue;
            };
            let mut number = u128::from(first);
            while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                number = number.saturating_mul(10).saturating_add(u128::from(d));
                chars.next();
            }
            let mut fraction = String::new();
            let mut after = chars.clone();
            if after.next() == Some(',') && after.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    fraction.push(d);
                }
            }
            parts.push((
                std::mem::take(&mut text),
                number.saturating_add(1),
                fraction,
            ));
        }
        parts.push((text, 0, String::new()));
        parts
    };
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

/// Порядок стандартных изделий (п. 4.2.6): категория стандарта, наименование, обозначение
/// стандарта, размеры. Группы по назначению из данных не видны.
pub(crate) fn standard_order(a: &str, b: &str) -> Ordering {
    fn split(name: &str) -> (&str, &str, &str) {
        let (word, rest) = name.split_once(' ').unwrap_or((name, ""));
        match ["ГОСТ", "ОСТ", "СТО", "ISO", "DIN"]
            .iter()
            .filter_map(|m| rest.find(m))
            .min()
        {
            Some(at) => (word, &rest[at..], &rest[..at]),
            None => (word, "", rest),
        }
    }
    // Категории в порядке п. 4.2.6: международные и иностранные, межгосударственные,
    // национальные, организаций, отраслевые. Без обозначения стандарта — среди ГОСТ.
    fn category(standard: &str) -> u8 {
        if standard.starts_with("ISO") || standard.starts_with("DIN") {
            0
        } else if standard.starts_with("ГОСТ Р") {
            2
        } else if standard.starts_with("СТО") {
            3
        } else if standard.starts_with("ОСТ") {
            4
        } else {
            1
        }
    }
    let (a, b) = (split(a), split(b));
    category(a.1)
        .cmp(&category(b.1))
        .then_with(|| natural(a.0, b.0))
        .then_with(|| natural(a.1, b.1))
        .then_with(|| natural(a.2.trim(), b.2.trim()))
}

fn order(section: Option<Section>, a: &Row, b: &Row) -> Ordering {
    match section {
        Some(Section::StandardProducts | Section::OtherProducts) => {
            standard_order(&a.name, &b.name)
        }
        Some(Section::Materials) => natural(&a.name, &b.name),
        _ => natural(&a.designation, &b.designation).then_with(|| natural(&a.name, &b.name)),
    }
}

fn row(item: &Item, usage: Option<&Quantity>, findings: &mut Vec<Finding>) -> Row {
    let p = &item.properties;
    let section = p.section;
    let (format_use, designation_use, quantity_use) =
        section.map_or((Use::Optional, Use::Optional, Use::Optional), columns);
    let label = match &p.designation {
        Some(d) => format!("{d} {}", p.name),
        None => p.name.clone(),
    };
    let mut warn = |clause: &str, message: String| {
        findings.push(Finding {
            severity: Severity::Warning,
            message: format!("«{label}»: {message}"),
            item: Some(item.id.clone()),
            rule: Some(reference(clause)),
        });
    };
    let mut cell = |value: Option<&str>, used: Use, graph: &str| -> String {
        let value = value.unwrap_or("").trim();
        match used {
            Use::Blank => String::new(),
            Use::Required if value.is_empty() => {
                warn("таблица 4.1", format!("не заполнена графа «{graph}»"));
                String::new()
            }
            _ => value.to_owned(),
        }
    };
    let mut format = cell(p.format.as_deref(), format_use, "Формат");
    let designation = cell(p.designation.as_deref(), designation_use, "Обозначение");
    let count = usage.map(|q| number(q.value));
    let quantity = cell(count.as_deref(), quantity_use, "Кол.");
    let mut note = p.note.clone().unwrap_or_default();
    let mut name = p.name.clone();
    // П. 4.2.17.6 и 4.2.17.7: в графе «Кол.» 10 мм единица не помещается, она в примечании.
    if let Some(unit) = usage.and_then(|q| q.unit.as_deref()) {
        note = if note.is_empty() {
            unit.to_owned()
        } else {
            format!("{unit}; {note}")
        };
    }

    // П. 4.2.17.6: у материалов количество с единицей.
    if section == Some(Section::Materials) && usage.is_some_and(|q| q.unit.is_none()) {
        warn(
            "4.2.17.6",
            "в «Кол.» нет единицы: задайте свойство «Количество», например «0,05 кг»".to_owned(),
        );
    }
    // П. 4.2.17.1: несколько форматов записываются через «*)».
    if format.contains(',') {
        note = format!("*) {format}; {note}");
        note = note.trim_end_matches([' ', ';']).to_owned();
        format = "*)".to_owned();
    }
    // П. 4.2.17.5 и 4.2.17.7: деталь без чертежа называется с материалом, в примечании масса.
    if format.eq_ignore_ascii_case("БЧ") && section == Some(Section::Parts) {
        match &p.material {
            Some(material) => name = format!("{name}, {material}"),
            None => warn(
                "4.2.17.5",
                "у детали без чертежа не задан материал".to_owned(),
            ),
        }
        if note.is_empty() {
            match p.mass_g {
                Some(mass) => note = format!("{} кг", number(mass / 1000.0)),
                None => warn(
                    "4.2.17.7",
                    "у детали без чертежа нужна масса: впишите её в примечание".to_owned(),
                ),
            }
        }
    }
    Row {
        item: item.id.clone(),
        format,
        zone: p.zone.clone().unwrap_or_default(),
        position: None,
        designation,
        name,
        quantity,
        note,
    }
}

/// Строит спецификацию на головное изделие: только его прямой состав (п. 4.2.2, 4.2.17.3).
pub fn build(assembly: &Assembly) -> Spec {
    let mut findings = assembly.validate();
    let mut groups: Vec<Group> = Vec::new();
    let Some(root) = assembly.item(&assembly.root) else {
        return Spec { groups, findings };
    };
    for usage in &root.children {
        let Some(item) = assembly.item(&usage.item) else {
            continue;
        };
        let section = item.properties.section;
        let mut row = row(item, usage.quantity.as_ref(), &mut findings);
        if section == Some(Section::Documentation) {
            // Таблица 4.1: зону и позицию у документов не заполняют.
            row.zone.clear();
        }
        if section.is_none() {
            findings.push(Finding {
                severity: Severity::Error,
                message: format!(
                    "«{}»: не задан раздел. Добавьте детали свойство «Раздел»",
                    item.properties.name
                ),
                item: Some(item.id.clone()),
                rule: Some(reference("4.2.3")),
            });
        }
        match groups.iter_mut().find(|g| g.section == section) {
            Some(group) => group.rows.push(row),
            None => groups.push(Group {
                section,
                rows: vec![row],
            }),
        }
    }
    // Разделы по п. 4.2.3, изделия без раздела в конце.
    groups.sort_by_key(|g| (g.section.is_none(), g.section));
    let mut position = 0u32;
    for group in &mut groups {
        let section = group.section;
        group.rows.sort_by(|a, b| order(section, a, b));
        // Таблица 4.1: у документов и комплектов позиций нет.
        if matches!(section, None | Some(Section::Documentation | Section::Kits)) {
            continue;
        }
        for row in &mut group.rows {
            position += 1;
            row.position = Some(position);
        }
    }
    Spec { groups, findings }
}
