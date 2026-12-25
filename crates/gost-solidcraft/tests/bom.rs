#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gost_model::Section;
use gost_solidcraft::bom_import::{documents, import};
use serde_json::json;

#[test]
fn rows_become_items_and_unclear_ones_keep_no_section() {
    let top = json!({"rows": [
        {"item": 1, "definition": "Стойка", "description": "Стойка", "part_number": "А.100",
         "bom_type": "normal", "count": 1, "material": "Default", "properties": {}},
        {"item": 2, "definition": "Винт", "description": "Винт М6×20 ГОСТ 11738-84",
         "bom_type": "purchased", "count": 4},
        {"item": 3, "definition": "Плата", "description": "Плата управления",
         "bom_type": "purchased", "count": 1},
        {"item": 4, "definition": "Смазка", "description": "Смазка Литол-24", "bom_type": "purchased",
         "count": 1, "properties": {"Раздел": "Материалы", "Количество": "0,05 кг"}},
    ]});
    let all = json!({"rows": [
        {"item": 1, "definition": "Стойка"}, {"item": "1.1", "definition": "Ребро"},
    ]});
    let root = json!({
        "properties": {"part_number": "А.000", "description": "Узел"},
        "metadata": {"ru.gost.spec": {"documents": [
            {"code": "СБ", "format": "A3", "name": "Сборочный чертеж"}]}},
    });
    let imported = import(&top, &all, &root, &documents(&root));
    let section = |id: &str| imported.assembly.item(id).unwrap().properties.section;
    assert_eq!(section("row-1"), Some(Section::AssemblyUnits));
    assert_eq!(section("row-2"), Some(Section::StandardProducts));
    assert_eq!(section("row-3"), None);
    assert_eq!(section("row-4"), Some(Section::Materials));
    assert_eq!(
        imported
            .assembly
            .item("document-0")
            .unwrap()
            .properties
            .designation
            .as_deref(),
        Some("А.000 СБ")
    );
    let spec = gost_core::spec::build(&imported.assembly);
    let lubricant = spec
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find(|r| r.item == "row-4")
        .unwrap();
    assert_eq!(
        (lubricant.quantity.as_str(), lubricant.note.as_str()),
        ("0,05", "кг")
    );
}
