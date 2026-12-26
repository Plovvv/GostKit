//!
//! Формы 1 и 1а приложения А ГОСТ Р 2.106-2019 с изменением 1. Миллиметры, начало координат
//! в левом нижнем углу листа. Рамку листа и основную надпись модуль не чертит.

use gost_model::{Finding, Severity};

use crate::spec::{Group, Row, Spec, reference};
use crate::title_block::{Form, Line};

/// Границы граф: «Формат» 6, «Зона» 6, «Поз.» 8, «Обозначение» 70, «Наименование» 63,
/// «Кол.» 10, «Примечание» 22 (приложение А, формы 1 и 1а).
pub const X: [f64; 8] = [20.0, 26.0, 32.0, 40.0, 110.0, 173.0, 183.0, 205.0];
/// Верх таблицы: A4 297 минус поле 5.
pub const TOP: f64 = 292.0;
/// Высота шапки.
pub const HEAD: f64 = 15.0;
/// Наименьшая высота строки.
pub const ROW: f64 = 8.0;
/// Высота букв в таблице (ГОСТ 2.304-81, п. 2.2).
pub const CAP: f64 = 5.0;
/// В узкой графе «Формат» буквы меньше: «А4» высотой 5 мм в 6 мм не помещается.
const FORMAT_CAP: f64 = 3.5;
/// Строка пишется не по середине: низ букв на этой высоте над чертой.
const BASE: f64 = 1.3;
const PAD: f64 = 1.0;
/// Нижнее поле листа.
const MARGIN: f64 = 5.0;
const NAME: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// Середина строки по высоте; по ширине левый край или середина, смотря по `align`.
    pub at: [f64; 2],
    pub cap: f64,
    pub align: Align,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub form: Form,
    /// Линии таблицы и шапки.
    pub grid: Vec<Line>,
    /// Строки таблицы: тексты и подчёркивания заголовков.
    pub texts: Vec<Text>,
    pub underlines: Vec<Line>,
}

/// Низ таблицы: над основной надписью формы 2 (первый лист) или 2а.
fn bottom(form: Form) -> f64 {
    MARGIN + form.height()
}

/// Сколько строк помещается на листе. Остаток высоты делится между строками.
pub fn rows_per_page(form: Form) -> usize {
    ((TOP - HEAD - bottom(form)) / ROW) as usize
}

fn row_height(form: Form) -> f64 {
    (TOP - HEAD - bottom(form)) / rows_per_page(form) as f64
}

/// Ширина строки чертёжным шрифтом GostKit Type A 75 при высоте прописных `cap`: ширины букв
/// из файла шрифта, в долях высоты прописной.
pub fn text_width(text: &str, cap: f64) -> f64 {
    let units: f64 = text
        .chars()
        .map(|c| match c {
            ' ' | '.' | ',' | 'I' | 'i' | 'j' => 0.21,
            '(' | ')' | 'l' => 0.31,
            'f' | 't' => 0.36,
            '1' => 0.39,
            '-' | '×' | 'J' | 'L' | 'r' => 0.5,
            'ш' | 'щ' | 'ф' | 'Ш' | 'Щ' | 'М' | 'm' | 'M' | 'w' | 'т' | '/' => 0.81,
            'Ф' | 'W' => 0.94,
            '№' => 1.0,
            'Ы' | 'Ъ' | 'Ю' | 'Х' | 'Ж' | 'ж' | 'X' => 0.71,
            c if c.is_uppercase() || c.is_ascii_digit() || c == 'м' || c == 'ы' || c == 'ю' => {
                0.64
            }
            _ => 0.57,
        })
        .sum();
    units * cap
}

/// Слова для переноса: обозначение стандарта («ГОСТ 11738-84») не разрывается.
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match words.last_mut() {
            Some(last)
                if matches!(last.as_str(), "ГОСТ" | "ОСТ" | "СТО" | "DIN" | "ISO" | "ТУ")
                    && word.starts_with(|c: char| c.is_ascii_digit()) =>
            {
                last.push(' ');
                last.push_str(word);
            }
            _ => words.push(word.to_owned()),
        }
    }
    words
}

/// Переносит по словам; слово длиннее графы режется по буквам.
pub fn wrap(text: &str, width: f64, cap: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in words(text) {
        let longer = if line.is_empty() {
            word.clone()
        } else {
            format!("{line} {word}")
        };
        if text_width(&longer, cap) <= width {
            line = longer;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for c in word.chars() {
            line.push(c);
            if text_width(&line, cap) > width && line.chars().count() > 1 {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(c);
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Ширина графы для текста.
fn room(column: usize) -> f64 {
    // В узких графах поля меньше.
    let width = X[column + 1] - X[column];
    if width <= 10.0 {
        width - 0.6
    } else {
        width - 2.0 * PAD
    }
}

/// Ячейки строки таблицы.
type Cells = [String; 7];

#[derive(Clone)]
enum Entry {
    Blank,
    Heading(String),
    Cells(Cells),
}

/// Строки таблицы для одного изделия.
fn item_lines(row: &Row) -> Vec<Cells> {
    let values = [
        row.format.clone(),
        row.zone.clone(),
        row.position.map(|p| p.to_string()).unwrap_or_default(),
        row.designation.clone(),
        row.name.clone(),
        row.quantity.clone(),
        row.note.clone(),
    ];
    // Переносятся только «Наименование» и «Примечание».
    let wrapped: Vec<Vec<String>> = values
        .into_iter()
        .enumerate()
        .map(|(column, value)| match column {
            NAME | 6 => wrap(&value, room(column), CAP),
            _ if value.is_empty() => Vec::new(),
            _ => vec![value],
        })
        .collect();
    let height = wrapped.iter().map(Vec::len).max().unwrap_or(0).max(1);
    (0..height)
        .map(|n| std::array::from_fn(|c| wrapped[c].get(n).cloned().unwrap_or_default()))
        .collect()
}

/// Куски, которые не разрываются между листами: заголовок с первой позицией и каждая позиция.
/// Пустые строки: одна перед первым разделом и после каждого заголовка, две между разделами.
fn blocks(groups: &[Group]) -> Vec<Vec<Entry>> {
    let mut blocks = Vec::new();
    for (number, group) in groups.iter().enumerate() {
        let mut head = vec![Entry::Blank; if number == 0 { 1 } else { 2 }];
        head.extend(
            wrap(group.title(), room(NAME), CAP)
                .into_iter()
                .map(Entry::Heading),
        );
        head.push(Entry::Blank);
        for row in &group.rows {
            head.extend(item_lines(row).into_iter().map(Entry::Cells));
            blocks.push(std::mem::take(&mut head));
        }
    }
    blocks
}

fn form_of(page: usize) -> Form {
    if page == 0 { Form::Text } else { Form::Next }
}

fn paginate(blocks: Vec<Vec<Entry>>) -> Vec<Vec<Entry>> {
    let mut pages: Vec<Vec<Entry>> = vec![Vec::new()];
    for mut block in blocks {
        loop {
            let limit = rows_per_page(form_of(pages.len() - 1));
            let used = pages.last().map_or(0, Vec::len);
            // В начале следующего листа хватает одной пустой строки.
            while used == 0
                && pages.len() > 1
                && matches!(block.as_slice(), [Entry::Blank, Entry::Blank, ..])
            {
                block.remove(0);
            }
            if used + block.len() <= limit {
                break;
            }
            if used == 0 {
                // Позиция длиннее листа: режем.
                let rest = block.split_off(limit);
                if let Some(page) = pages.last_mut() {
                    *page = std::mem::replace(&mut block, rest);
                }
            }
            pages.push(Vec::new());
        }
        if let Some(page) = pages.last_mut() {
            page.append(&mut block);
        }
    }
    pages
}

fn line(from: [f64; 2], to: [f64; 2], thick: bool) -> Line {
    Line { from, to, thick }
}

/// Линии таблицы.
pub fn grid(form: Form) -> Vec<Line> {
    let low = bottom(form);
    let height = row_height(form);
    let [left, .., right] = X;
    // Крайние линии таблицы это рамка листа. Колонки и низ шапки основные, строки тонкие.
    let mut lines: Vec<Line> = X[1..7]
        .iter()
        .map(|&x| line([x, low], [x, TOP], true))
        .collect();
    for n in 0..rows_per_page(form) {
        let y = TOP - HEAD - n as f64 * height;
        lines.push(line([left, y], [right, y], n == 0));
    }
    lines.push(line([left, low], [right, low], true));
    lines
}

/// Подписи граф, читаемые горизонтально.
pub fn headers() -> Vec<Text> {
    let middle = |c: usize| (X[c] + X[c + 1]) / 2.0;
    let y = TOP - HEAD / 2.0;
    let text = |c: usize, dy: f64, text: &str| Text {
        at: [middle(c), y + dy],
        cap: CAP,
        align: Align::Centre,
        text: text.to_owned(),
    };
    vec![
        text(3, 0.0, "Обозначение"),
        text(4, 0.0, "Наименование"),
        text(6, 3.5, "Приме-"),
        text(6, -3.5, "чание"),
    ]
}

/// Подписи узких граф: пишутся снизу вверх. `at` это середина на листе.
pub fn vertical_headers() -> Vec<Text> {
    [(0, "Формат"), (1, "Зона"), (2, "Поз."), (5, "Кол.")]
        .into_iter()
        .map(|(c, text)| Text {
            at: [(X[c] + X[c + 1]) / 2.0, TOP - HEAD / 2.0],
            cap: 3.5,
            align: Align::Centre,
            text: text.to_owned(),
        })
        .collect()
}

/// Раскладывает спецификацию по листам.
pub fn layout(spec: &Spec) -> (Vec<Page>, Vec<Finding>) {
    let mut findings = Vec::new();
    let pages = paginate(blocks(&spec.groups))
        .into_iter()
        .enumerate()
        .map(|(number, entries)| {
            let form = form_of(number);
            let height = row_height(form);
            let mut texts = Vec::new();
            let mut underlines = Vec::new();
            for (n, entry) in entries.into_iter().enumerate() {
                let low = TOP - HEAD - (n as f64 + 1.0) * height;
                let middle = |c: usize| (X[c] + X[c + 1]) / 2.0;
                match entry {
                    Entry::Blank => {}
                    Entry::Heading(text) => {
                        // П. 4.2.3: заголовок в графе «Наименование», подчёркнут.
                        let half = text_width(&text, CAP) / 2.0;
                        let y = low + BASE + CAP / 2.0;
                        let under = low + 0.5;
                        underlines.push(line(
                            [middle(NAME) - half, under],
                            [middle(NAME) + half, under],
                            false,
                        ));
                        texts.push(Text {
                            at: [middle(NAME), y],
                            cap: CAP,
                            align: Align::Centre,
                            text,
                        });
                    }
                    Entry::Cells(cells) => {
                        for (c, text) in cells.into_iter().enumerate() {
                            if text.is_empty() {
                                continue;
                            }
                            let normal = if c == 0 { FORMAT_CAP } else { CAP };
                            let width = text_width(&text, normal);
                            // Что не помещается, пишется мельче. Ниже обычной высоты об этом
                            // сказано.
                            let cap = normal.min(normal * room(c) / width).max(2.5);
                            if cap < FORMAT_CAP {
                                findings.push(Finding {
                                    severity: Severity::Warning,
                                    message: format!(
                                        "лист {}: «{text}» не помещается в графу, написано мельче",
                                        number + 1
                                    ),
                                    item: None,
                                    rule: Some(reference("приложение А")),
                                });
                            }
                            let y = low + BASE + cap / 2.0;
                            let (x, align) = match c {
                                3 | NAME | 6 => (X[c] + PAD, Align::Left),
                                _ => (middle(c), Align::Centre),
                            };
                            texts.push(Text {
                                at: [x, y],
                                cap,
                                align,
                                text,
                            });
                        }
                    }
                }
            }
            Page {
                form,
                grid: grid(form),
                texts,
                underlines,
            }
        })
        .collect();
    (pages, findings)
}
