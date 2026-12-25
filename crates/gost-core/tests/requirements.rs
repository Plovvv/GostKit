use gost_core::requirements::{add, item, items, set_reference, text};

#[test]
fn hand_edited_text_is_renumbered() {
    let typed = "1 Окалину удалить.\n\nсвоя строка без номера\n7.  Ещё одна.\n2,5 мм припуск.";
    assert_eq!(
        items(typed),
        [
            "Окалину удалить.",
            "своя строка без номера",
            "Ещё одна.",
            "2,5 мм припуск."
        ]
    );
    assert_eq!(
        text(&items("5 Один.\nДва.")).unwrap(),
        "1\u{a0}Один.\n2\u{a0}Два."
    );
    assert_eq!(text(&[]), None);
}

#[test]
fn tolerances_name_the_standard_and_replace_each_other() {
    let grade = item("deviations", "12", "", 0).unwrap();
    assert_eq!(grade, "Общие допуски по ГОСТ 30893.1: H12, h12, ±IT12/2.");
    let class = item("deviations", "f", "", 0).unwrap();
    assert_eq!(class, "Общие допуски по ГОСТ 30893.1-f.");
    let mut all = vec!["Окалину удалить.".to_string()];
    add(&mut all, grade);
    add(&mut all, class.clone());
    assert_eq!(all, ["Окалину удалить.".to_string(), class]);
}

#[test]
fn values_are_required_where_the_item_needs_them() {
    assert_eq!(item("radius", "", " ", 0), None);
    assert_eq!(
        item("radius", "", "5 мм", 0).unwrap(),
        "Неуказанные радиусы скруглений 5\u{a0}мм."
    );
    assert_eq!(
        item("hardness", "", "40...45 HRC", 0).unwrap(),
        "Твёрдость 40...45 HRC."
    );
}

#[test]
fn reference_item_follows_the_marks() {
    let mut all = vec!["Окалину удалить.".to_string()];
    set_reference(&mut all, 1);
    assert_eq!(all[0], "*\u{a0}Размер для справок.");
    set_reference(&mut all, 2);
    assert_eq!(all[0], "*\u{a0}Размеры для справок.");
    assert_eq!(all.len(), 2);
    set_reference(&mut all, 0);
    assert_eq!(all, ["Окалину удалить."]);
}
