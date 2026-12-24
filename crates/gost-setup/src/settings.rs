//! Правка настроек SolidCraft (`app.ron`): меняются только два значения, остальной текст
//! остаётся байт в байт.
//!
//! Настройки лежат в `app.ron` строкой JSON внутри строки RON, поэтому кавычки там записаны
//! как `\"`.

/// Значение настройки `key`, как оно записано в файле.
pub fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let (start, end) = span(text, key)?;
    text.get(start..end)
}

/// Текст с новым значением настройки `key`. `None`, если такой настройки в файле нет или
/// значение нельзя записать без экранирования.
pub fn replace(text: &str, key: &str, new: &str) -> Option<String> {
    if new.contains(['"', '\\']) {
        return None;
    }
    let (start, end) = span(text, key)?;
    Some(format!("{}{new}{}", text.get(..start)?, text.get(end..)?))
}

fn span(text: &str, key: &str) -> Option<(usize, usize)> {
    let marker = format!("\\\"{key}\\\":\\\"");
    let start = text.find(&marker)? + marker.len();
    let end = start + text.get(start..)?.find("\\\"")?;
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RON: &str =
        r#"{"prefs": "{\"a\":1,\"part_drawing_template\":\"iso-a4-part\",\"b\":true}"}"#;

    #[test]
    fn replaces_only_the_value() {
        assert_eq!(value(RON, "part_drawing_template"), Some("iso-a4-part"));
        let new = replace(RON, "part_drawing_template", "C:/Папка/a.json").unwrap_or_default();
        assert_eq!(new, RON.replace("iso-a4-part", "C:/Папка/a.json"));
        assert_eq!(
            replace(&new, "part_drawing_template", "iso-a4-part").as_deref(),
            Some(RON)
        );
    }

    #[test]
    fn refuses_what_it_cannot_write() {
        assert_eq!(replace(RON, "assembly_drawing_template", "x"), None);
        assert_eq!(replace(RON, "part_drawing_template", "C:\\a"), None);
    }
}
