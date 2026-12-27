//!
//! Листы документов ГОСТ: ведомость покупных изделий, лист регистрации изменений,
//! титульный лист и лист утверждения.
//!
//! Миллиметры, начало координат в левом нижнем углу листа. Рамку листа и основную надпись
//! модуль не чертит. Чего нет в данных, то остаётся пустым.

use std::collections::BTreeMap;

use crate::sheet::{self, Align, Page, Text};
use crate::spec::{number, standard_order};
use crate::title_block::{Form, Line};

/// Границы граф ведомости покупных изделий (форма 5).
const X: [f64; 12] = [
    20.0, 27.0, 87.0, 132.0, 202.0, 257.0, 327.0, 343.0, 359.0, 375.0, 391.0, 415.0,
];
const TOP: f64 = 292.0;
const HEAD: f64 = 27.0;
/// Черта между общим «Количество» и его графами.
const QUANTITY: f64 = 283.0;
const ROW: f64 = 8.0;
const FIRST_ROWS: usize = 24;
const NEXT_ROWS: usize = 29;
const CAP: f64 = 3.5;
const PAD: f64 = 1.0;
const BASE: f64 = 1.3;

/// Лист документа: таблица и тексты на ней.
#[derive(Clone, Debug, PartialEq)]
pub struct DocPage {
    pub page: Page,
    /// Тексты, повёрнутые на 90°, `at` в координатах листа.
    pub vertical: Vec<Text>,
}

/// Строка ведомости покупных изделий.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Purchase {
    pub name: String,
    pub document: String,
    pub code: String,
    pub supplier: String,
    pub parent: String,
    pub quantity: f64,
    pub unit: Option<String>,
}

fn line(from: [f64; 2], to: [f64; 2], thick: bool) -> Line {
    Line { from, to, thick }
}

fn text(at: [f64; 2], cap: f64, align: Align, text: &str) -> Text {
    Text {
        at,
        cap,
        align,
        text: text.to_owned(),
    }
}

fn middle(column: usize) -> f64 {
    (X[column] + X[column + 1]) / 2.0
}

/// Строки одной графы, выровненные по середине клетки.
fn stack(texts: &mut Vec<Text>, x: f64, y: f64, width: f64, cap: f64, align: Align, text: &str) {
    let lines = sheet::wrap(text, width, cap);
    let step = cap * 1.5;
    let count = lines.len().saturating_sub(1) as f64;
    for (n, line) in lines.into_iter().enumerate() {
        texts.push(Text {
            at: [x, y + count * step / 2.0 - n as f64 * step],
            cap,
            align,
            text: line,
        });
    }
}

// ───── Ведомость покупных изделий ─────

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Fasteners,
    Bearings,
    Other,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Fasteners => "Крепежные изделия",
            Kind::Bearings => "Подшипники",
            Kind::Other => "Прочие изделия",
        }
    }
}

fn kind(name: &str) -> Kind {
    let word = name.split_whitespace().next().unwrap_or_default();
    let word = word
        .trim_matches(|c: char| !c.is_alphabetic())
        .to_lowercase();
    match word.as_str() {
        "болт" | "винт" | "гайка" | "шайба" | "шпилька" | "шплинт" | "штифт" | "заклепка"
        | "заклёпка" => Kind::Fasteners,
        "подшипник" => Kind::Bearings,
        _ => Kind::Other,
    }
}

/// Ключ объединения одинаковых изделий.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    name: String,
    document: String,
    code: String,
    supplier: String,
    unit: Option<String>,
}

#[derive(Clone)]
enum Entry {
    Blank,
    Heading(String),
    Cells {
        cells: Box<[String; 11]>,
        /// Над строкой итога черта в графе «всего» (п. 4.5.3.9).
        total: bool,
    },
}

fn capacity(page: usize) -> usize {
    if page == 0 { FIRST_ROWS } else { NEXT_ROWS }
}

fn form_of(page: usize) -> Form {
    if page == 0 { Form::Text } else { Form::Next }
}

/// Разбивает позиции по листам: позиция не рвётся, заголовок едет с первой позицией.
fn paginate(blocks: Vec<Vec<Entry>>) -> Vec<Vec<Entry>> {
    let mut pages: Vec<Vec<Entry>> = vec![Vec::new()];
    for mut block in blocks {
        loop {
            let limit = capacity(pages.len() - 1);
            let used = pages.last().map_or(0, Vec::len);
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

fn empty_cells() -> [String; 11] {
    std::array::from_fn(|_| String::new())
}

/// Разворачивает логическую строку в строки листа по числу переносов.
fn physical(cells: [String; 11], total: bool) -> Vec<Entry> {
    let wrapped: Vec<Vec<String>> = cells
        .iter()
        .enumerate()
        .map(|(column, value)| match column {
            1 | 3 | 4 | 5 => sheet::wrap(value, X[column + 1] - X[column] - 2.0, CAP),
            _ if value.is_empty() => Vec::new(),
            _ => vec![value.clone()],
        })
        .collect();
    let height = wrapped.iter().map(Vec::len).max().unwrap_or(0).max(1);
    (0..height)
        .map(|n| Entry::Cells {
            cells: Box::new(std::array::from_fn(|c| {
                wrapped[c].get(n).cloned().unwrap_or_default()
            })),
            total: total && n == 0,
        })
        .collect()
}

/// Строки одной позиции: по строке на каждое «куда входит», затем итог.
fn position(key: &Key, parents: &[(String, f64)]) -> Vec<Entry> {
    let total: f64 = parents.iter().map(|(_, quantity)| quantity).sum();
    let many = parents.len() > 1;
    let mut entries = Vec::new();
    for (parent, quantity) in parents {
        let mut cells = empty_cells();
        cells[1] = key.name.clone();
        cells[2] = key.code.clone();
        cells[3] = key.document.clone();
        cells[4] = key.supplier.clone();
        cells[5] = parent.clone();
        cells[6] = number(*quantity);
        if !many {
            cells[9] = number(total);
        }
        if let Some(unit) = &key.unit {
            cells[10] = unit.clone();
        }
        entries.extend(physical(cells, false));
    }
    if many {
        let mut cells = empty_cells();
        cells[9] = number(total);
        if let Some(unit) = &key.unit {
            cells[10] = unit.clone();
        }
        entries.extend(physical(cells, true));
    }
    entries
}

fn blocks(items: &[Purchase]) -> Vec<Vec<Entry>> {
    let mut groups: BTreeMap<Key, Vec<(String, f64)>> = BTreeMap::new();
    for item in items {
        let key = Key {
            name: item.name.clone(),
            document: item.document.clone(),
            code: item.code.clone(),
            supplier: item.supplier.clone(),
            unit: item.unit.clone(),
        };
        let parents = groups.entry(key).or_default();
        match parents
            .iter_mut()
            .find(|(parent, _)| *parent == item.parent)
        {
            Some((_, quantity)) => *quantity += item.quantity,
            None => parents.push((item.parent.clone(), item.quantity)),
        }
    }
    let mut list: Vec<(Key, Vec<(String, f64)>)> = groups.into_iter().collect();
    list.sort_by(|a, b| {
        let first = format!("{} {}", a.0.name, a.0.document);
        let second = format!("{} {}", b.0.name, b.0.document);
        kind(&a.0.name)
            .cmp(&kind(&b.0.name))
            .then_with(|| standard_order(&first, &second))
    });

    let mut blocks: Vec<Vec<Entry>> = Vec::new();
    let mut start = 0;
    let mut section = 0;
    while start < list.len() {
        let mut end = start + 1;
        while end < list.len() && kind(&list[end].0.name) == kind(&list[start].0.name) {
            end += 1;
        }
        let single = end - start == 1;
        for (n, (key, parents)) in list[start..end].iter().enumerate() {
            let mut block = Vec::new();
            if n == 0 && !single {
                // П. 4.5.2: заголовок подчёркнут, пустая строка до и после.
                block.extend(std::iter::repeat_n(
                    Entry::Blank,
                    if section == 0 { 1 } else { 2 },
                ));
                block.extend(
                    sheet::wrap(kind(&key.name).title(), X[2] - X[1] - 2.0 * PAD, CAP)
                        .into_iter()
                        .map(Entry::Heading),
                );
                block.push(Entry::Blank);
            }
            block.extend(position(key, parents));
            blocks.push(block);
        }
        start = end;
        section += 1;
    }
    blocks
}

fn grid(form: Form) -> Vec<Line> {
    let rows = if form == Form::Text {
        FIRST_ROWS
    } else {
        NEXT_ROWS
    };
    let low = TOP - HEAD - rows as f64 * ROW;
    let mut lines: Vec<Line> = (1..11)
        .map(|column| {
            // Линии между графами количества не заходят в общий заголовок.
            let top = if matches!(column, 7..=9) {
                QUANTITY
            } else {
                TOP
            };
            line([X[column], low], [X[column], top], true)
        })
        .collect();
    lines.push(line([X[0], TOP - HEAD], [X[11], TOP - HEAD], true));
    lines.push(line([X[6], QUANTITY], [X[10], QUANTITY], true));
    for n in 1..rows {
        let y = TOP - HEAD - n as f64 * ROW;
        lines.push(line([X[0], y], [X[11], y], false));
    }
    lines.push(line([X[0], low], [X[11], low], true));
    lines
}

fn headers() -> (Vec<Text>, Vec<Text>) {
    let mut texts = Vec::new();
    let mut vertical = Vec::new();
    let y = (TOP + TOP - HEAD) / 2.0;
    vertical.push(Text {
        at: [middle(0), y],
        cap: CAP,
        align: Align::Centre,
        text: "№ строки".to_owned(),
    });
    for column in [1, 2, 3, 4, 5, 10] {
        stack(
            &mut texts,
            middle(column),
            y,
            X[column + 1] - X[column] - 2.0 * PAD,
            CAP,
            Align::Centre,
            match column {
                1 => "Наименование",
                2 => "Код продукции",
                3 => "Обозначение документа на поставку",
                4 => "Поставщик",
                5 => "Куда входит (обозначение)",
                _ => "Примечание",
            },
        );
    }
    // «Количество» общее над четырьмя графами, под ним их подписи.
    texts.push(text(
        [(X[6] + X[10]) / 2.0, (TOP + QUANTITY) / 2.0],
        CAP,
        Align::Centre,
        "Количество",
    ));
    // Подписи в две строки: в графе 16 мм одной строкой им тесно.
    let y = (QUANTITY + TOP - HEAD) / 2.0;
    for (column, label) in [
        (6, ["на", "изделие"].as_slice()),
        (7, &["в ком-", "плекты"]),
        (8, &["на регу-", "лировку"]),
        (9, &["всего"]),
    ] {
        let first = y + (label.len() - 1) as f64 * 2.0;
        for (row, part) in label.iter().enumerate() {
            let at = [middle(column), first - row as f64 * 4.0];
            texts.push(text(at, 2.5, Align::Centre, part));
        }
    }
    (texts, vertical)
}

fn purchased_page(entries: Vec<Entry>, number: usize) -> DocPage {
    let form = form_of(number);
    let mut lines = grid(form);
    let mut texts = Vec::new();
    let mut underlines = Vec::new();
    let (mut table, vertical) = headers();
    texts.append(&mut table);
    let mut row = 0;
    for (n, entry) in entries.into_iter().enumerate() {
        let low = TOP - HEAD - (n as f64 + 1.0) * ROW;
        // Графа «№ строки» нумерует строки листа заново на каждом листе.
        row += 1;
        texts.push(text(
            [middle(0), low + BASE + CAP / 2.0],
            CAP,
            Align::Centre,
            &row.to_string(),
        ));
        match entry {
            Entry::Blank => {}
            Entry::Heading(heading) => {
                let half = sheet::text_width(&heading, CAP) / 2.0;
                underlines.push(line(
                    [middle(1) - half, low + 0.5],
                    [middle(1) + half, low + 0.5],
                    false,
                ));
                texts.push(text(
                    [middle(1), low + BASE + CAP / 2.0],
                    CAP,
                    Align::Centre,
                    &heading,
                ));
            }
            Entry::Cells { cells, total } => {
                if total {
                    let top = low + ROW;
                    lines.push(line([X[9], top], [X[10], top], false));
                }
                for (column, value) in cells.into_iter().enumerate() {
                    if value.is_empty() || column == 0 {
                        continue;
                    }
                    let (x, align) = match column {
                        2 | 6..=9 => (middle(column), Align::Centre),
                        _ => (X[column] + PAD, Align::Left),
                    };
                    texts.push(text([x, low + BASE + CAP / 2.0], CAP, align, &value));
                }
            }
        }
    }
    DocPage {
        page: Page {
            form,
            grid: lines,
            texts,
            underlines,
        },
        vertical,
    }
}

/// Ведомость покупных изделий (ГОСТ Р 2.106-2019, п. 4.5, формы 5 и 5а, A3).
pub fn purchased_list(items: &[Purchase]) -> Vec<DocPage> {
    paginate(blocks(items))
        .into_iter()
        .enumerate()
        .map(|(number, entries)| purchased_page(entries, number))
        .collect()
}

// ───── Лист регистрации изменений ─────

const LOG_X: [f64; 11] = [
    20.0, 30.0, 48.0, 66.0, 84.0, 102.0, 122.0, 147.0, 177.0, 193.0, 205.0,
];
const LOG_TOP: f64 = 282.0;
const LOG_HEAD: f64 = 257.0;
const LOG_SPLIT: f64 = 274.0;
const LOG_BOTTOM: f64 = 20.0;
const LOG_TITLE: f64 = 287.0;

fn log_middle(column: usize) -> f64 {
    (LOG_X[column] + LOG_X[column + 1]) / 2.0
}

/// Лист регистрации изменений (ГОСТ Р 2.503-2023, приложение Б, форма 3), A4.
pub fn change_log() -> DocPage {
    let mut grid = Vec::new();
    for (column, &x) in LOG_X.iter().enumerate().take(10).skip(1) {
        // Линии внутри «Номеров листов» не заходят в их общий заголовок.
        let top = if matches!(column, 2..=4) {
            LOG_SPLIT
        } else {
            LOG_TOP
        };
        grid.push(line([x, LOG_BOTTOM], [x, top], true));
    }
    for (y, x0, x1) in [
        (LOG_TOP, LOG_X[0], LOG_X[10]),
        (LOG_HEAD, LOG_X[0], LOG_X[10]),
        (LOG_SPLIT, LOG_X[1], LOG_X[5]),
    ] {
        grid.push(line([x0, y], [x1, y], true));
    }
    // Строки по 8 мм, остаток высоты делится между ними.
    let rows = ((LOG_HEAD - LOG_BOTTOM) / 8.0).floor().max(1.0) as usize;
    let step = (LOG_HEAD - LOG_BOTTOM) / rows as f64;
    for n in 1..rows {
        let y = LOG_HEAD - n as f64 * step;
        grid.push(line([LOG_X[0], y], [LOG_X[10], y], false));
    }
    grid.push(line([LOG_X[0], LOG_BOTTOM], [LOG_X[10], LOG_BOTTOM], true));

    let mut texts = vec![text(
        [(LOG_X[0] + LOG_X[10]) / 2.0, LOG_TITLE],
        5.0,
        Align::Centre,
        "Лист регистрации изменений",
    )];
    stack(
        &mut texts,
        (LOG_X[1] + LOG_X[5]) / 2.0,
        (LOG_TOP + LOG_SPLIT) / 2.0,
        LOG_X[5] - LOG_X[1] - 2.0,
        CAP,
        Align::Centre,
        "Номера листов (страниц)",
    );
    stack(
        &mut texts,
        log_middle(0),
        (LOG_TOP + LOG_HEAD) / 2.0,
        LOG_X[1] - LOG_X[0] - 1.0,
        CAP,
        Align::Centre,
        "Изм.",
    );
    for (column, label) in [
        (1, ["изменен-", "ных"]),
        (2, ["заменен-", "ных"]),
        (3, ["новых", ""]),
        (4, ["аннули-", "рованных"]),
    ] {
        let lines: Vec<&str> = label.into_iter().filter(|s| !s.is_empty()).collect();
        let count = lines.len().saturating_sub(1) as f64;
        let step = CAP * 1.5;
        for (n, line) in lines.into_iter().enumerate() {
            texts.push(text(
                [
                    log_middle(column),
                    (LOG_SPLIT + LOG_HEAD) / 2.0 + count * step / 2.0 - n as f64 * step,
                ],
                CAP,
                Align::Centre,
                line,
            ));
        }
    }
    for (column, label) in [
        (5, "Всего листов (страниц) в докум."),
        (6, "Номер документа"),
        (7, "Входящий № сопроводит. документа и дата"),
        (8, "Подпись"),
        (9, "Дата"),
    ] {
        stack(
            &mut texts,
            log_middle(column),
            (LOG_TOP + LOG_HEAD) / 2.0,
            LOG_X[column + 1] - LOG_X[column] - 1.0,
            // «Подпись» в графе 16 мм крупнее не входит одним словом.
            if column == 8 { 2.5 } else { CAP },
            Align::Centre,
            label,
        );
    }
    DocPage {
        page: Page {
            form: Form::Next,
            grid,
            texts,
            underlines: Vec::new(),
        },
        vertical: Vec::new(),
    }
}

// ───── Титульный лист и лист утверждения ─────

/// Поля титульного листа и листа утверждения.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    pub lu: bool,
    pub ministry: String,
    pub organization: String,
    pub agree_post: String,
    pub agree_name: String,
    pub approve_post: String,
    pub approve_name: String,
    pub product: String,
    pub document: String,
    pub designation: String,
    pub developer: String,
    pub norm_controller: String,
    pub year: String,
}

const PAGE_WIDTH: f64 = 175.0;
const PAGE_CENTRE: f64 = 112.5;

fn down_centre(texts: &mut Vec<Text>, y: &mut f64, cap: f64, width: f64, value: &str) {
    for line in sheet::wrap(value, width, cap) {
        texts.push(text([PAGE_CENTRE, *y], cap, Align::Centre, &line));
        *y -= cap * 1.5;
    }
}

fn down_left(texts: &mut Vec<Text>, x: f64, y: &mut f64, width: f64, value: &str) {
    for line in sheet::wrap(value, width, CAP) {
        texts.push(text([x, *y], CAP, Align::Left, &line));
        *y -= 6.0;
    }
}

fn agreement(texts: &mut Vec<Text>, x: f64, heading: &str, post: &str, name: &str, year: &str) {
    if post.is_empty() && name.is_empty() {
        return;
    }
    let mut y = 245.0;
    down_left(texts, x, &mut y, 60.0, heading);
    if !post.is_empty() {
        down_left(texts, x, &mut y, 60.0, post);
    }
    if !name.is_empty() {
        down_left(texts, x, &mut y, 60.0, &format!("___________ {name}"));
    }
    if !year.is_empty() {
        down_left(
            texts,
            x,
            &mut y,
            60.0,
            &format!("«___» __________ {year} г."),
        );
    }
}

/// Титульный лист и лист утверждения (ГОСТ Р 2.105-2019, раздел 8, рисунок 23), A4.
pub fn title_page(t: &Title) -> DocPage {
    let mut texts = Vec::new();
    let mut y = 283.0;
    down_centre(&mut texts, &mut y, CAP, PAGE_WIDTH, &t.ministry);
    y = y.min(275.0);
    down_centre(&mut texts, &mut y, CAP, PAGE_WIDTH, &t.organization);

    agreement(
        &mut texts,
        30.0,
        "СОГЛАСОВАНО",
        &t.agree_post,
        &t.agree_name,
        &t.year,
    );
    agreement(
        &mut texts,
        140.0,
        "УТВЕРЖДАЮ",
        &t.approve_post,
        &t.approve_name,
        &t.year,
    );

    let mut y = 185.0;
    down_centre(
        &mut texts,
        &mut y,
        7.0,
        PAGE_WIDTH,
        &t.product.to_uppercase(),
    );
    y = y.min(170.0);
    down_centre(&mut texts, &mut y, 5.0, PAGE_WIDTH, &t.document);

    if t.lu {
        texts.push(text(
            [PAGE_CENTRE, 155.0],
            7.0,
            Align::Centre,
            "ЛИСТ УТВЕРЖДЕНИЯ",
        ));
    }
    if !t.designation.is_empty() {
        let mut designation = t.designation.to_uppercase();
        if t.lu {
            designation.push_str("-ЛУ");
        }
        let mut y = 140.0;
        down_centre(&mut texts, &mut y, 7.0, PAGE_WIDTH, &designation);
    }

    let x = if t.lu { 125.0 } else { 30.0 };
    let width = 75.0;
    let mut y = 95.0;
    for (label, name) in [
        ("Разработал", &t.developer),
        ("Нормоконтроль", &t.norm_controller),
    ] {
        if name.is_empty() {
            continue;
        }
        down_left(&mut texts, x, &mut y, width, label);
        down_left(&mut texts, x, &mut y, width, &format!("___________ {name}"));
        if !t.year.is_empty() {
            down_left(
                &mut texts,
                x,
                &mut y,
                width,
                &format!("«___» __________ {} г.", t.year),
            );
        }
    }

    if !t.year.is_empty() {
        texts.push(text([PAGE_CENTRE, 12.0], CAP, Align::Centre, &t.year));
    }
    DocPage {
        page: Page {
            form: Form::Next,
            grid: Vec::new(),
            texts,
            underlines: Vec::new(),
        },
        vertical: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bolt(n: usize) -> Purchase {
        Purchase {
            name: format!("Болт М{n}"),
            document: format!("ГОСТ 7798-{n}"),
            parent: "А.1".to_owned(),
            quantity: 1.0,
            ..Purchase::default()
        }
    }

    #[test]
    fn many_items_continue_on_the_next_form() {
        let items: Vec<Purchase> = (1..=30).map(bolt).collect();
        let pages = purchased_list(&items);
        assert!(pages.len() >= 2);
        if let Some(first) = pages.first() {
            assert_eq!(first.page.form, Form::Text);
        }
        if let Some(next) = pages.get(1) {
            assert_eq!(next.page.form, Form::Next);
        }
    }

    #[test]
    fn two_parents_get_a_total_row() {
        let items = vec![
            Purchase {
                name: "Болт М10".to_owned(),
                document: "ГОСТ 7798-70".to_owned(),
                parent: "А.1".to_owned(),
                quantity: 1.0,
                ..Purchase::default()
            },
            Purchase {
                name: "Болт М10".to_owned(),
                document: "ГОСТ 7798-70".to_owned(),
                parent: "А.2".to_owned(),
                quantity: 2.0,
                ..Purchase::default()
            },
        ];
        let pages = purchased_list(&items);
        let Some(page) = pages.first() else {
            return;
        };
        assert!(
            page.page
                .texts
                .iter()
                .any(|t| t.text == "А.1" && t.align == Align::Left)
        );
        assert!(
            page.page
                .texts
                .iter()
                .any(|t| t.text == "А.2" && t.align == Align::Left)
        );
        assert!(
            page.page
                .texts
                .iter()
                .any(|t| t.text == "3" && (t.at[0] - (X[9] + X[10]) / 2.0).abs() < 0.01)
        );
        assert!(page.page.grid.iter().any(|l| !l.thick
            && (l.from[0] - X[9]).abs() < 0.01
            && (l.to[0] - X[10]).abs() < 0.01));
    }

    #[test]
    fn texts_stay_inside_the_sheet() {
        let items = vec![
            Purchase {
                name: "Болт с длинным наименованием М10×40 и ещё словами".to_owned(),
                document: "ГОСТ 7798-70 с длинным дополнением".to_owned(),
                supplier: "Очень длинное название поставщика".to_owned(),
                parent: "АБВГ.001.000 с дополнением".to_owned(),
                quantity: 12.0,
                unit: Some("шт".to_owned()),
                ..Purchase::default()
            },
            bolt(2),
        ];
        for doc in purchased_list(&items) {
            for text in &doc.page.texts {
                let width = sheet::text_width(&text.text, text.cap);
                let (x0, x1) = match text.align {
                    Align::Left => (text.at[0], text.at[0] + width),
                    Align::Centre => (text.at[0] - width / 2.0, text.at[0] + width / 2.0),
                };
                assert!(x0 >= 20.0 - 0.01 && x1 <= 415.0 + 0.01, "{}", text.text);
                assert!(text.at[1] >= 5.0 && text.at[1] <= 292.0);
            }
            for text in &doc.vertical {
                assert!(text.at[0] >= 20.0 && text.at[0] <= 415.0);
                assert!(text.at[1] >= 5.0 && text.at[1] <= 292.0);
            }
        }
    }

    #[test]
    fn empty_list_has_one_page_without_rows() {
        let pages = purchased_list(&[]);
        assert_eq!(pages.len(), 1);
        let Some(page) = pages.first() else {
            return;
        };
        assert_eq!(page.page.form, Form::Text);
        assert!(
            !page
                .page
                .texts
                .iter()
                .any(|t| { t.at[0] < 27.0 && t.text.chars().all(|c| c.is_ascii_digit()) })
        );
    }

    #[test]
    fn change_log_has_its_title_and_lines() {
        let doc = change_log();
        assert_eq!(doc.page.form, Form::Next);
        assert!(
            doc.page
                .texts
                .iter()
                .any(|t| t.text == "Лист регистрации изменений" && t.cap == 5.0)
        );
        assert!(doc.page.grid.iter().any(|l| l.thick
            && (l.from[1] - 282.0).abs() < 0.01
            && (l.to[1] - 282.0).abs() < 0.01));
    }

    #[test]
    fn title_page_has_upper_case_and_lu_suffix() {
        let doc = title_page(&Title {
            lu: true,
            designation: "АБВГ.001".to_owned(),
            product: "Изделие".to_owned(),
            developer: "Иванов".to_owned(),
            year: "2026".to_owned(),
            ..Title::default()
        });
        assert_eq!(doc.page.form, Form::Next);
        assert!(doc.page.grid.is_empty());
        assert!(doc.page.texts.iter().any(|t| t.text == "АБВГ.001-ЛУ"));
        assert!(doc.page.texts.iter().any(|t| t.text == "ИЗДЕЛИЕ"));
        assert!(doc.page.texts.iter().any(|t| t.text == "ЛИСТ УТВЕРЖДЕНИЯ"));
        assert!(doc.page.texts.iter().any(|t| t.text.contains("Иванов")));
        assert!(!doc.page.texts.iter().any(|t| t.text == "Нормоконтроль"));
    }

    #[test]
    fn empty_title_page_is_empty() {
        let doc = title_page(&Title::default());
        assert!(doc.page.texts.is_empty());
        assert!(doc.page.grid.is_empty());
    }
}
