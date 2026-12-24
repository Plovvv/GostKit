#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::Path;

use gost_model::{Assembly, Fasteners, Materials, Section, Usage};

fn read(path: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .unwrap()
}

fn example() -> Assembly {
    serde_json::from_str(&read("examples/assembly.json")).unwrap()
}

fn messages(assembly: &Assembly) -> Vec<String> {
    assembly.validate().into_iter().map(|f| f.message).collect()
}

#[test]
fn the_example_is_valid_and_round_trips() {
    let assembly = example();
    assert_eq!(messages(&assembly), Vec::<String>::new());
    let text = serde_json::to_string(&assembly).unwrap();
    assert_eq!(serde_json::from_str::<Assembly>(&text).unwrap(), assembly);
}

#[test]
fn sections_sort_in_the_order_of_the_standard() {
    let mut sections = vec![
        Section::Kits,
        Section::StandardProducts,
        Section::SoftwareAndDatabases,
        Section::Parts,
    ];
    sections.sort();
    assert_eq!(
        sections,
        [
            Section::Parts,
            Section::SoftwareAndDatabases,
            Section::StandardProducts,
            Section::Kits
        ]
    );
}

#[test]
fn broken_data_is_reported() {
    let mut assembly = example();
    assembly.items[2].children.push(Usage {
        item: "stand".into(),
        quantity: None,
    });
    assert!(
        messages(&assembly)
            .iter()
            .any(|m| m.contains("само в себя"))
    );

    let mut assembly = example();
    assembly.items[0].children[1].item = "nothing".into();
    assembly.items[0].children[2]
        .quantity
        .as_mut()
        .unwrap()
        .value = 0.0;
    assembly.items[3].properties.name = " ".into();
    assert_eq!(messages(&assembly).len(), 3);
}

#[test]
fn an_item_used_twice_is_not_a_cycle() {
    let mut assembly = example();
    assembly.items[2].children.push(Usage {
        item: "screw".into(),
        quantity: None,
    });
    assert_eq!(messages(&assembly), Vec::<String>::new());
}

#[test]
fn the_data_tables_parse_and_ids_are_unique() {
    let materials: Materials = toml::from_str(&read("data/materials.toml")).unwrap();
    let fasteners: Fasteners = toml::from_str(&read("data/fasteners.toml")).unwrap();
    let mut ids = BTreeSet::new();
    let all = materials
        .material
        .iter()
        .map(|m| &m.id)
        .chain(fasteners.fastener.iter().map(|f| &f.id));
    for id in all {
        assert!(ids.insert(id), "повторяется id {id}");
    }
}
