use gost_core::requirements::Requirements;

#[test]
fn items_are_numbered_and_grouped() {
    let text = Requirements {
        coating: " Хим.Окс.прм ".into(),
        tolerances: "14".into(),
        radius: "5 мм".into(),
        reference_sizes: true,
        hardness: "40…45 HRC".into(),
        custom: vec![String::new(), "Маркировать на бирке.".into()],
        ..Default::default()
    }
    .text();
    assert_eq!(
        text.as_deref(),
        Some(
            "1\u{a0}40…45 HRC.\n\
             2\u{a0}*\u{a0}Размеры для справок.\n\
             3\u{a0}Неуказанные предельные отклонения размеров H14, h14, ±IT14/2.\n\
             4\u{a0}Неуказанные радиусы скруглений 5\u{a0}мм.\n\
             5\u{a0}Покрытие: Хим.Окс.прм.\n\
             6\u{a0}Маркировать на бирке."
        )
    );
}

#[test]
fn nothing_chosen_gives_no_text() {
    assert_eq!(Requirements::default().text(), None);
}
