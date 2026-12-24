use serde::{Deserialize, Serialize};

/// Ссылка на пункт стандарта. Каждое правило в коде называет свой источник.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandardRef {
    /// Обозначение без года: «ГОСТ Р 2.106».
    pub standard: String,
    /// Год редакции.
    pub year: u16,
    /// Пункт или таблица: «4.2.3», «таблица 1».
    pub clause: String,
    /// Номер последнего учтённого изменения.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amendment: Option<u8>,
}

/// Откуда взято значение в таблице данных.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub reference: StandardRef,
    /// `true` только если значение сверено с текстом самого стандарта.
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Документ по этим данным будет неверным.
    Error,
    /// Стоит проверить человеку.
    Warning,
}

/// Замечание для конструктора.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub severity: Severity,
    /// Простыми словами: что не так и что сделать.
    pub message: String,
    /// Изделие, к которому относится замечание ([`crate::Item::id`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<StandardRef>,
}
