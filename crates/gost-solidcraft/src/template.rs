//! Шаблон чертежа SolidCraft с рамкой и основной надписью формы 1.
//!
//! Рамка листа это рамка чертежа SolidCraft без зон и меток. Графы со значениями из модели это
//! штатная основная надпись SolidCraft. Линии двух толщин, подписи и повёрнутые графы это значки
//! (symbols) на листе: у них есть толстые и тонкие линии и поворот.

use gost_core::title_block::{self as tb, Block, Fill, Form};
use serde_json::{Value, json};

const LEFT: f64 = 20.0;
const MARGIN: f64 = 5.0;
const SHEET_ID: &str = "0000000000001";
/// Шрифт типа А с наклоном около 75° по ГОСТ 2.304, п. 2.1: `fonts/`, сделан из свободного
/// OpenGost (SIL OFL 1.1). Должен быть установлен: иначе SolidCraft молча берёт свой встроенный.
const FONT: &str = "GostKit Type A 75";

/// Лист, для которого делается шаблон.
#[derive(Clone, Copy, Debug)]
pub struct Paper {
    /// Как формат называет SolidCraft: `a4`.
    pub code: &'static str,
    /// Как его пишут в графе 32: `А4`.
    pub title: &'static str,
    pub width: f64,
    pub height: f64,
}

impl Paper {
    /// Толщина основной линии s, мм (ГОСТ 2.303, п. 5: от 0,5 до 1,4). Тонкая равна s/2.
    /// У листов с большей стороной 841 мм и больше тонкая не может быть тоньше 0,3 мм
    /// (п. 6, табл. 2), поэтому у них s = 0,7. Та же пара идёт в группу линий чертежа:
    /// линии видов получаются такой же толщины, как линии рамки.
    pub fn line(&self) -> (f64, &'static str) {
        if self.width.max(self.height) >= 841.0 {
            (0.7, "0.7")
        } else {
            (0.5, "0.5")
        }
    }

    /// Тот же лист, повёрнутый другой стороной.
    pub fn turned(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
            ..self
        }
    }

    /// Лист больше A4 в книжном положении: у него основная надпись идёт вдоль короткой стороны,
    /// а графа 26 стоит вертикально справа вверху (ГОСТ Р 2.104-2023, приложение В, рис. В.3).
    pub fn large_portrait(&self) -> bool {
        self.height > self.width && self.code != "a4"
    }

    fn orientation(&self) -> &'static str {
        if self.width > self.height {
            "landscape"
        } else {
            "portrait"
        }
    }
}

const fn paper(code: &'static str, title: &'static str, width: f64, height: f64) -> Paper {
    Paper {
        code,
        title,
        width,
        height,
    }
}

/// A4 только вертикально (ГОСТ Р 2.104, п. Б.5). Остальные здесь горизонтальные; книжными их
/// делает [`Paper::turned`].
pub const PAPERS: [Paper; 5] = [
    paper("a4", "А4", 210.0, 297.0),
    paper("a3", "А3", 420.0, 297.0),
    paper("a2", "А2", 594.0, 420.0),
    paper("a1", "А1", 841.0, 594.0),
    paper("a0", "А0", 1189.0, 841.0),
];

fn field(source: &str, key: &str) -> Value {
    json!({"field": {"source": source, "key": key}})
}

/// Что стоит в графе. Пустое содержимое человек набирает сам.
fn content(fill: Fill) -> Value {
    match fill {
        Fill::Name => json!([field("component", "description")]),
        Fill::Designation => json!([field("component", "part_number")]),
        Fill::Material => json!([field("component", "material")]),
        Fill::Mass => json!([field("component", "mass")]),
        Fill::Scale => json!([field("sheet", "scale")]),
        Fill::SheetCount => json!([{"text": "Листов "}, field("sheet", "count")]),
        Fill::Organization => json!([field("drawing", "organization")]),
        Fill::Author => json!([field("drawing", "author")]),
        Fill::SheetNumber => json!([field("sheet", "number")]),
        Fill::SheetTotal => json!([field("sheet", "count")]),
        Fill::Manual => json!([]),
    }
}

/// SolidCraft центрирует по высоте только одну строку, а перенесённые пишет от верха графы.
/// Пустая подпись (неразрывный пробел) высотой `cap` опускает начало текста на `cap + 1` мм:
/// две строки встают ближе к середине, одна опускается на половину этого. Значения: наименование
/// (высота графы 25) и материал (15).
fn top_space(fill: Fill) -> Value {
    let cap = match fill {
        Fill::Name => 2.0,
        Fill::Material => 0.3,
        _ => return Value::Null,
    };
    json!({"text": "\u{a0}", "cap_mm": cap})
}

/// Значение, которое значок берёт сам: у него нет отступов клетки, и помещается 3,5.
fn symbol_value(fill: Fill) -> Option<Value> {
    match fill {
        Fill::Author => Some(json!([field("drawing", "author")])),
        Fill::SheetCount => Some(json!([{"text": "Листов "}, field("sheet", "count")])),
        Fill::SheetNumber => Some(json!([field("sheet", "number")])),
        Fill::SheetTotal => Some(json!([field("sheet", "count")])),
        _ => None,
    }
}

/// Графы с фамилиями: «Разраб.» показывает значок, остальные плагин пишет надписями.
fn signature(graph: &str) -> bool {
    matches!(
        graph,
        "developer" | "checker" | "technical_control" | "norm_control" | "approver"
    )
}

fn title_block(kind: Form, thick: f64) -> Value {
    let form = kind.block();
    let cells: Vec<Value> = form
        .graphs
        .iter()
        // Значения в строке 5 мм клетка SolidCraft не даёт набрать выше 2,6: они идут значками.
        // Клеток под фамилиями нет совсем: в строке 5 мм клетка набирает не выше 2,6, и
        // набранное двойным щелчком ложилось мелким поверх фамилии или рядом с ней.
        .filter(|graph| symbol_value(graph.fill).is_none() && !signature(&graph.id))
        .map(|graph| {
            let [x0, y0, x1, y1] = graph.rect;
            // Нижняя строка граничит с рамкой: снизу у неё половина основной линии, сверху
            // половина тонкой, и по 1 мм отступа SolidCraft. При s = 0,7 в строке 5 мм
            // остаётся 2,475 мм, поэтому шрифт там 2,45 вместо 2,5 (допуск ГОСТ 2.304).
            let room = y1 - y0 - thick * 0.75 - 2.0;
            let cap = if y0 == 0.0 {
                graph.cap.min((room * 20.0).floor() / 20.0)
            } else {
                graph.cap
            };
            json!({
                "name": graph.id,
                // SolidCraft считает от правого нижнего угла надписи.
                "rect_mm": [x0 - tb::WIDTH, y0, x1 - tb::WIDTH, y1],
                "label": top_space(graph.fill),
                "kind": {"text": {
                    "content": content(graph.fill),
                    "cap_mm": cap,
                    "align": if graph.left { "left" } else { "centre" },
                    "fit": {"wrap": false},
                }},
            })
        })
        .collect();
    json!({
        "size_mm": [tb::WIDTH, kind.height()],
        // Контур надписи весь закрыт основными линиями значка и рамки. Сам SolidCraft
        // чертит его тонким: с основной 0,7 в строке 5 мм не помещался бы текст 2,5.
        "outline_line_mm": thick / 2.0,
        "cell_line_mm": thick / 2.0,
        "cells": cells,
    })
}

fn pieces(block: &Block) -> Vec<Value> {
    let lines = block.lines.iter().map(|line| {
        let kind = if line.thick { "visible" } else { "thin" };
        json!({"stroke": {"line": kind, "closed": false,
            "path": [{"type": "line", "a": line.from, "b": line.to}]}})
    });
    let labels = block.labels.iter().map(|label| {
        let [x, y] = label.at;
        let align = if label.left { "left" } else { "centre" };
        json!({"text": {"at": [x, y], "cap_mm": label.cap, "align": align,
            "content": [{"text": label.text}]}})
    });
    lines.chain(labels).collect()
}

/// Текст значка: `at` это середина строки, по ширине и по высоте.
fn text(at: [f64; 2], cap: f64, content: Value) -> Value {
    json!({"text": {"at": at, "cap_mm": cap, "align": "centre", "content": content}})
}

struct Placed {
    name: &'static str,
    pieces: Vec<Value>,
    at: [f64; 2],
    degrees: f64,
}

/// Значки листа и их места.
fn symbols(paper: Paper, kind: Form) -> Vec<Placed> {
    let form = kind.block();
    let corner = [paper.width - MARGIN - tb::WIDTH, MARGIN];

    let mut main = pieces(&form);
    for graph in &form.graphs {
        let Some(content) = symbol_value(graph.fill) else {
            continue;
        };
        let [x0, y0, x1, y1] = graph.rect;
        let y = (y0 + y1) / 2.0;
        main.push(if graph.left {
            json!({"text": {"at": [x0 + tb::INDENT, y], "cap_mm": graph.cap, "align": "left",
                "content": content}})
        } else {
            text([(x0 + x1) / 2.0, y], graph.cap, content)
        });
    }
    // Графы 31 и 32 в полосе под рамкой.
    main.push(text([90.0, -2.5], 3.5, json!([{"text": "Копировал"}])));
    main.push(text(
        [160.0, -2.5],
        3.5,
        json!([{"text": format!("Формат {}", paper.title)}]),
    ));

    let (w26, h26) = tb::GRAPH_26;
    let mut graph26 = pieces(&tb::graph_26());
    graph26.push(text(
        [w26 / 2.0, h26 / 2.0],
        5.0,
        json!([field("drawing", "number")]),
    ));

    let mut placed = vec![
        Placed {
            name: "gost_title_block",
            pieces: main,
            at: corner,
            degrees: 0.0,
        },
        Placed {
            name: "gost_graphs_19_23",
            pieces: pieces(&tb::side_bottom()),
            at: [LEFT, MARGIN],
            degrees: 90.0,
        },
    ];
    // Графы 24 и 25 бывают на первом листе.
    if kind != Form::Next {
        placed.push(Placed {
            name: "gost_graphs_24_25",
            pieces: pieces(&tb::side_top()),
            at: [LEFT, paper.height - MARGIN - 120.0],
            degrees: 90.0,
        });
    }
    // Графа 26 только у чертежей (п. Б.3). Слева вверху она повёрнута на 180°: начало значка в
    // его правом верхнем углу на листе. У книжных листов больше A4 она справа вверху и
    // повёрнута на 90°: начало значка в его правом нижнем углу.
    if kind == Form::First {
        let (at, degrees) = if paper.large_portrait() {
            ([paper.width - MARGIN, paper.height - MARGIN - w26], 90.0)
        } else {
            ([LEFT + w26, paper.height - MARGIN], 180.0)
        };
        placed.push(Placed {
            name: "gost_graph_26",
            pieces: graph26,
            at,
            degrees,
        });
    }
    placed
}

/// Имя файла шаблона без расширения.
pub fn file_name(paper: Paper, kind: Form) -> String {
    let suffix = match kind {
        Form::First => "",
        Form::Text => "-text",
        Form::Next => "-next",
    };
    // У листов больше A4 два положения: книжный называется отдельно.
    let suffix = if paper.large_portrait() {
        format!("-portrait{suffix}")
    } else {
        suffix.to_string()
    };
    format!("gost-{}{suffix}", paper.code)
}

/// Все шаблоны: чертёжный лист каждого формата в обоих положениях, листы текстового документа
/// на A4 и следующий лист на A3.
pub fn all() -> Vec<(Paper, Form)> {
    let mut all: Vec<_> = PAPERS.into_iter().map(|p| (p, Form::First)).collect();
    let [a4, a3, ..] = PAPERS;
    all.extend(
        PAPERS
            .into_iter()
            .skip(1)
            .map(|p| (p.turned(), Form::First)),
    );
    all.extend([
        (a4, Form::Text),
        (a4, Form::Next),
        (a3.turned(), Form::Next),
    ]);
    all
}

/// Идентификатор SolidCraft: 13 знаков, не повторяется внутри чертежа.
fn id(n: usize) -> String {
    format!("{n:013}")
}

/// Файл шаблона (`.json`) для одного формата.
pub fn template(paper: Paper, kind: Form) -> Value {
    let symbols = symbols(paper, kind);
    let (thick, group) = paper.line();
    let definitions: Vec<Value> = symbols
        .iter()
        .enumerate()
        .map(|(n, s)| json!({"id": id(100 + n), "name": s.name, "pieces": s.pieces}))
        .collect();
    let placed: Vec<Value> = symbols
        .iter()
        .enumerate()
        .map(|(n, s)| {
            json!({
                "id": id(200 + n),
                "symbol": id(100 + n),
                "anchor": {"sheet": SHEET_ID},
                "at": s.at,
                "angle": s.degrees.to_radians(),
                "scale": 1.0,
            })
        })
        .collect();
    json!({
        "format": "solidcraft-drawing/32",
        "id": id(2),
        "name": format!("ГОСТ {}", paper.title),
        "language": "ru",
        "font": FONT,
        "line_group": group,
        "projection": "first",
        "drafting_profile": crate::profile::settings()["profile"].clone(),
        "text_height": 3.5,
        "units": "follow_model",
        "sources": [],
        "symbols": definitions,
        "placed_symbols": placed,
        "sheets": [{
            "id": SHEET_ID,
            "name": "Лист 1",
            "dpi": 300.0,
            "scale": null,
            "documents": null,
            "excluded": {"count": false, "print": false},
            "sheet": {"orientation": paper.orientation(), "size": {"standard": paper.code}},
            "border": {
                "margins": {"left_mm": LEFT, "right_mm": MARGIN, "top_mm": MARGIN, "bottom_mm": MARGIN},
                "filing_margin": false,
                "drawing_border_line_mm": thick,
                "grid": "none",
                "grid_border_mm": MARGIN,
                "label_sides": "iso",
                "skip_i_and_o": true,
                "zone_labels": false,
                "centring_mark_mm": null,
                "centring_mark_start": "sheet_edge",
                "trimming_mark_mm": null,
            },
            "title_block": title_block(kind, thick),
        }],
    })
}
