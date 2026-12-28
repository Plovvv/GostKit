//! Число в графе «Масса»: в килограммах, с запятой и без обозначения единицы.

/// SolidCraft показывает массу как «0.14 kg», а на чертеже с десятичной запятой
/// (SolidCraft 0.75.0) как «0,14 kg»: два знака после разделителя.
fn solidcraft_number(shown: &str) -> Option<&str> {
    let number = shown.strip_suffix(" kg")?;
    number.replace(',', ".").parse::<f64>().ok().map(|_| number)
}

fn significant(number: &str) -> bool {
    number.chars().any(|c| ('1'..='9').contains(&c))
}

/// Масса из граммов: два знака после запятой, а у лёгких деталей столько,
/// чтобы появилась значащая цифра («0,004»).
fn from_grams(grams: f64) -> Option<String> {
    if !(grams.is_finite() && grams > 0.0) {
        return None;
    }
    (2..=9)
        .map(|decimals| format!("{:.*}", decimals, grams / 1000.0))
        .find(|number| significant(number))
        .map(|number| number.replace('.', ","))
}

/// Что записать в графу. `shown` это значение SolidCraft, `grams` точная масса,
/// нужна только когда SolidCraft округлил её до нуля.
pub fn for_title_block(shown: &str, grams: Option<f64>) -> Option<String> {
    let number = solidcraft_number(shown)?;
    if significant(number) {
        Some(number.replace('.', ","))
    } else {
        from_grams(grams?)
    }
}

/// Нужна ли точная масса в граммах: SolidCraft показал одни нули.
pub fn needs_grams(shown: &str) -> bool {
    solidcraft_number(shown).is_some_and(|number| !significant(number))
}

/// Похоже ли записанное в графе на число. Другой текст («—», «см. табл.»)
/// человек вписал сам, его не трогают.
pub fn is_number(text: &str) -> bool {
    let (whole, part) = text.split_once(',').unwrap_or((text, "0"));
    [whole, part]
        .iter()
        .all(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comma_from_solidcraft_loses_the_unit_too() {
        assert_eq!(for_title_block("0,07 kg", None).as_deref(), Some("0,07"));
        assert!(needs_grams("0,00 kg"));
    }

    #[test]
    fn comma_without_unit() {
        assert_eq!(for_title_block("0.14 kg", None).as_deref(), Some("0,14"));
        assert_eq!(for_title_block("12.00 kg", None).as_deref(), Some("12,00"));
    }

    #[test]
    fn light_parts_keep_a_significant_digit() {
        assert!(needs_grams("0.00 kg"));
        assert_eq!(
            for_title_block("0.00 kg", Some(4.2)).as_deref(),
            Some("0,004")
        );
        assert_eq!(
            for_title_block("0.00 kg", Some(0.03)).as_deref(),
            Some("0,00003")
        );
        assert_eq!(for_title_block("0.00 kg", Some(0.0)), None);
        assert_eq!(for_title_block("0.00 kg", None), None);
    }

    #[test]
    fn other_text_is_not_a_mass() {
        assert_eq!(for_title_block("", None), None);
        assert_eq!(for_title_block("см. табл.", None), None);
        assert!(is_number("0,01") && is_number("3"));
        assert!(!is_number("—") && !is_number("0.01 kg") && !is_number(""));
    }
}
