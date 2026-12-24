//! Спецификация в таблицу CSV. Задача: tasks/002-spec-csv.md

use crate::spec::Spec;

/// Графы в порядке п. 4.2.17 ГОСТ Р 2.106-2019.
const HEADER: [&str; 7] = [
    "Формат",
    "Зона",
    "Поз.",
    "Обозначение",
    "Наименование",
    "Кол.",
    "Примечание",
];

/// Поле CSV. Текст, похожий на формулу, получает апостроф, чтобы Excel его не считал.
fn field(value: &str) -> String {
    let guard = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    let value = format!("{guard}{value}");
    if value.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value
    }
}

/// UTF-8 с меткой BOM и разделителем «;»: открывается в Excel.
pub fn csv(spec: &Spec) -> String {
    let mut out = String::from("\u{feff}");
    let mut record = |values: [&str; 7]| {
        out.push_str(&values.map(field).join(";"));
        out.push_str("\r\n");
    };
    record(HEADER);
    for group in &spec.groups {
        record(["", "", "", "", group.title(), "", ""]);
        for row in &group.rows {
            let position = row.position.map(|p| p.to_string()).unwrap_or_default();
            record([
                &row.format,
                &row.zone,
                &position,
                &row.designation,
                &row.name,
                &row.quantity,
                &row.note,
            ]);
        }
    }
    out
}
