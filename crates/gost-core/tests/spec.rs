#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gost_core::export::csv;
use gost_core::sheet::{layout, rows_per_page, text_width, wrap};
use gost_core::spec::{build, natural};
use gost_core::title_block::Form;
use gost_model::{Assembly, Section};

fn example() -> Assembly {
    serde_json::from_str(include_str!("../../../examples/assembly.json")).unwrap()
}

#[test]
fn sections_go_in_order_and_positions_skip_documents() {
    let spec = build(&example());
    let sections: Vec<_> = spec.groups.iter().map(|g| g.section).collect();
    assert_eq!(
        sections,
        [
            Some(Section::Documentation),
            Some(Section::Parts),
            Some(Section::StandardProducts),
            Some(Section::Materials),
        ]
    );
    let positions: Vec<_> = spec
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.position)
        .collect();
    assert_eq!(positions, [None, Some(1), Some(2), Some(3)]);
    let grease = &spec.groups[3].rows[0];
    assert_eq!(
        (grease.quantity.as_str(), grease.note.as_str()),
        ("0,05", "кг")
    );
}

#[test]
fn digits_compare_as_numbers() {
    assert!(natural("АБВГ.2", "АБВГ.10").is_lt());
    assert!(natural("Винт М6", "Винт М10").is_lt());
}

#[test]
fn standard_designation_is_not_broken() {
    let lines = wrap("Винт М6×20 ГОСТ 11738-84", 61.0, 5.0);
    assert!(
        lines.iter().any(|l| l.contains("ГОСТ 11738-84")),
        "{lines:?}"
    );
    assert!(lines.iter().all(|l| text_width(l, 5.0) <= 61.0));
}

#[test]
fn long_specification_continues_on_next_sheets() {
    let mut assembly = example();
    let plate = assembly.item("plate").unwrap().clone();
    for n in 0..60 {
        let mut item = plate.clone();
        item.id = format!("part-{n}");
        let root = assembly.items.iter_mut().find(|i| i.id == "stand").unwrap();
        let mut usage = root.children[1].clone();
        usage.item.clone_from(&item.id);
        root.children.push(usage);
        assembly.items.push(item);
    }
    let (pages, findings) = layout(&build(&assembly));
    assert_eq!(rows_per_page(Form::Text), 29);
    assert_eq!(rows_per_page(Form::Next), 32);
    assert_eq!(pages.len(), 3);
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(pages[0].form, Form::Text);
    assert!(pages[1..].iter().all(|p| p.form == Form::Next));
}

#[test]
fn table_text_does_not_become_an_excel_formula() {
    let mut assembly = example();
    assembly.items[2].properties.name = "=1+1".to_owned();
    let table = csv(&build(&assembly));
    assert!(table.starts_with('\u{feff}'));
    assert!(table.contains("'=1+1"));
}
