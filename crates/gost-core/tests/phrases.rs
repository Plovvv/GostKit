use gost_core::phrases::{Phrases, STANDARD};

#[test]
fn own_and_changed_phrases_are_kept_apart_from_the_standard_ones() {
    let mut phrases = Phrases::default();
    assert_eq!(phrases.list().len(), STANDARD.len());

    assert!(phrases.add(" Деталь обезжирить. "));
    assert!(!phrases.add("Деталь обезжирить."));
    assert!(phrases.set(STANDARD[0], Some("Размеры обеспеч. инстр.")));
    assert!(phrases.set(STANDARD[1], None));
    assert!(phrases.set("Деталь обезжирить.", Some("Деталь промыть.")));

    let list = phrases.list();
    assert_eq!(list[0], "Размеры обеспеч. инстр.");
    assert_eq!(list[1], STANDARD[2]);
    assert_eq!(list.last().map(String::as_str), Some("Деталь промыть."));

    // Правка изменённой фразы и возврат исходной.
    assert!(phrases.set("Размеры обеспеч. инстр.", Some(STANDARD[0])));
    assert!(phrases.add(STANDARD[1]));
    assert!(phrases.set("Деталь промыть.", None));
    assert_eq!(phrases, Phrases::default());
    assert!(!phrases.set("Нет такой.", None));
}

#[test]
fn own_phrases_survive_a_changed_standard_list() {
    // Так выглядят настройки после версии, в которой были встроенные фразы, убранные теперь.
    let stored =
        r#"{"added":["Моя фраза."],"changed":{"Старая.":"Старая по-моему.","Убранная.":null}}"#;
    let mut phrases: Phrases = serde_json::from_str(stored).unwrap();
    phrases.adopt();
    assert_eq!(phrases.list().len(), STANDARD.len() + 2);
    assert!(phrases.added.contains(&"Старая по-моему.".to_string()));
    assert!(phrases.changed.is_empty());
}
