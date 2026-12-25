//! Технические требования на чертеже: ГОСТ Р 2.316-2023.
//!
//! Текст требований — обычный многострочный текст, его правят и руками: каждый непустой абзац —
//! пункт. При вставке пункты нумеруются заново, сквозной нумерацией, каждый с новой строки (6.6).
//! Заголовок не пишется, пока на листе нет технической характеристики (6.9).

/// Неразрывный пробел: номер не отрывается от первого слова, число от единицы.
const NB: char = '\u{a0}';

/// Пункты с выбором или значением: имя и название в списке окна.
pub const KINDS: [(&str, &str); 6] = [
    ("reference", "Размеры для справок"),
    ("deviations", "Неуказанные отклонения"),
    ("form", "Допуски формы и расположения"),
    ("radius", "Неуказанные радиусы"),
    ("hardness", "Твёрдость"),
    ("coating", "Покрытие"),
];

/// Варианты пункта: имя и название. Пусто — выбирать нечего. Первый берётся по умолчанию.
pub fn variants(kind: &str) -> Vec<(String, String)> {
    let pair = |name: &str, title: String| (name.to_string(), title);
    match kind {
        "deviations" => {
            let grades = ["14", "12", "13", "15", "16", "17"];
            let classes = [
                ("m", "средний"),
                ("f", "точный"),
                ("c", "грубый"),
                ("v", "очень грубый"),
            ];
            let grades = grades.map(|g| pair(g, format!("H{g}, h{g}, ±IT{g}/2")));
            let classes = classes.map(|(c, name)| pair(c, format!("ГОСТ 30893.1-{c} ({name})")));
            grades.into_iter().chain(classes).collect()
        }
        "form" => ["mK", "mH", "mL"]
            .map(|c| pair(c, format!("ГОСТ 30893.2-{c}")))
            .into(),
        _ => Vec::new(),
    }
}

/// Подсказка в поле значения, если пункту нужно значение.
pub fn value_hint(kind: &str) -> Option<&'static str> {
    match kind {
        "radius" => Some("мм, например 5"),
        "hardness" => Some("например 40...45 HRC"),
        "coating" => Some("например Ц9.хр"),
        _ => None,
    }
}

fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.ends_with(['.', '!', '?', ':', ';']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

/// Пункт о справочных размерах по их числу на чертеже (ГОСТ 2.307-2011, п. 4.3).
pub fn reference(marks: usize) -> String {
    let word = if marks == 1 {
        "Размер"
    } else {
        "Размеры"
    };
    format!("*{NB}{word} для справок.")
}

/// Текст пункта. `None`, если для него не хватает значения.
pub fn item(kind: &str, variant: &str, value: &str, marks: usize) -> Option<String> {
    let value = value.trim();
    let filled = !value.is_empty();
    let variant = match variants(kind) {
        all if all.iter().any(|(name, _)| name == variant) => variant.to_string(),
        all => all.into_iter().next().map(|v| v.0).unwrap_or_default(),
    };
    match kind {
        "reference" => Some(reference(marks)),
        "deviations" if variant.parse::<u8>().is_ok() => Some(format!(
            "Общие допуски по ГОСТ 30893.1: H{variant}, h{variant}, ±IT{variant}/2."
        )),
        "deviations" => Some(format!("Общие допуски по ГОСТ 30893.1-{variant}.")),
        "form" => Some(format!("Общие допуски ГОСТ 30893.2-{variant}.")),
        "radius" => {
            let value = value.trim_end_matches("мм").trim();
            filled.then(|| format!("Неуказанные радиусы скруглений {value}{NB}мм."))
        }
        "hardness" if value.starts_with(|c: char| c.is_ascii_digit()) => {
            Some(format!("Твёрдость {}", sentence(value)))
        }
        "hardness" => filled.then(|| sentence(value)),
        "coating" => filled.then(|| format!("Покрытие: {}", sentence(value))),
        _ => None,
    }
}

/// Пункты набранного текста: непустые строки без своих номеров.
pub fn items(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| {
            let line = line.trim();
            let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
            let digits = line.len() - rest.len();
            let after = rest.trim_start_matches(['.', ')']);
            // Номер — одна-две цифры и пробел; «2,5 мм» и «1×45°» номерами не считаются.
            match after.strip_prefix([' ', NB, '\t']) {
                Some(item) if (1..=2).contains(&digits) => item.trim(),
                _ => line,
            }
        })
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Готовый текст: по пункту в строке, с номером без точки. `None`, если пунктов нет.
pub fn text(items: &[String]) -> Option<String> {
    let lines: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(i, item)| format!("{}{NB}{item}", i + 1))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn is_reference(item: &str) -> bool {
    item.starts_with('*') && item.contains("для справок")
}

/// Что в требованиях может быть только одно: новый такой пункт заменяет старый.
fn single(item: &str) -> Option<usize> {
    let starts = [
        "Общие допуски по ГОСТ 30893.1",
        "Общие допуски ГОСТ 30893.2",
        "Неуказанные радиусы скруглений",
    ];
    if is_reference(item) {
        return Some(starts.len());
    }
    starts.iter().position(|start| item.starts_with(start))
}

/// Добавляет пункт в конец (о справочных размерах — в начало). Повтор не добавляется.
pub fn add(items: &mut Vec<String>, item: String) {
    if items.contains(&item) {
        return;
    }
    let group = single(&item);
    match group.and_then(|group| items.iter().position(|i| single(i) == Some(group))) {
        Some(i) => items[i] = item,
        None if is_reference(&item) => items.insert(0, item),
        None => items.push(item),
    }
}

/// Приводит пункт о справочных размерах к числу звёздочек: нет звёздочек — нет пункта.
pub fn set_reference(items: &mut Vec<String>, marks: usize) {
    if marks == 0 {
        items.retain(|item| !is_reference(item));
    } else {
        add(items, reference(marks));
    }
}
