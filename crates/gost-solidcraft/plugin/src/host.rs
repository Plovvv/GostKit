//! Общее для всех команд: сообщения пользователю и ошибки. И вызовы команд SolidCraft.

use crate::craft::plugin::commands;
use crate::craft::plugin::log::{self, Level};
use crate::craft::plugin::types::{FieldFailure, PluginError, Value as PanelValue};
use crate::craft::plugin::ui::{self, Datum};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Текст в строке состояния и в списке сообщений. Уровень `warn` выбран намеренно: сообщения
/// уровня `info` SolidCraft в строке состояния не показывает.
pub fn say(text: &str) {
    if !MUTED.load(Ordering::Relaxed) {
        log::log(Level::Warn, clipped(text, LOG_BYTES));
        show(text);
    }
}

/// Длиннее SolidCraft в журнал не берёт и обрывает всю команду.
const LOG_BYTES: usize = 1024;

/// Начало строки не длиннее `bytes` байт, не разрывая букву.
fn clipped(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Длина строки в панели: строки списка не переносятся сами.
const WIDTH: usize = 28;

/// Строки панели «ГОСТ»: действия и справка. Это списки, а не кнопки и не текст: кнопки и текст в
/// панелях SolidCraft не прокручиваются, и в низкой панели нижнее пропадает. Строки нарезаны и
/// пронумерованы заранее: заполнению панели при смене документа SolidCraft даёт всего миллион
/// инструкций. Порядок строк — по алфавиту номеров; номер действия кончается именем его записи.
const ROWS: [(&str, &str); 45] = [
    ("/do/100-apply/name", "Оформить по ГОСТ"),
    ("/do/101-open-title-block/name", "Основная надпись"),
    ("/do/102-open-roughness/name", "Шероховатость"),
    ("/do/103-position/name", "Позиция"),
    ("/do/104-open-spec/name", "Спецификация"),
    ("/do/105-open-requirements/name", "Техтребования"),
    ("/do/106-open-roughness-common/name", "Общая шероховатость"),
    ("/do/107-reference-size/name", "Звёздочка у размера"),
    ("/do/108-hole-label/name", "Подписать отверстие"),
    ("/do/109-position-update/name", "Оформить позиции"),
    ("/do/110-open-spec-section/name", "Раздел детали"),
    ("/do/111-diameter/name", "Диаметры по ГОСТ"),
    ("/do/112-open-purchased-list/name", "Ведомости"),
    ("/do/113-change-log/name", "Лист изменений"),
    ("/do/114-open-title-page/name", "Титульный лист"),
    ("/do/115-local-section/name", "Местный разрез"),
    ("/help/000/name", "Оформить по ГОСТ: чинит"),
    ("/help/001/name", "рамку после смены формата,"),
    ("/help/002/name", "обновляет массу и подписи."),
    ("/help/003/name", "Основная надпись: меняйте"),
    ("/help/004/name", "здесь, а не на листе."),
    ("/help/005/name", "Шероховатость: в «Дизайне»"),
    ("/help/006/name", "щёлкните по грани, потом по"),
    ("/help/007/name", "строке."),
    ("/help/008/name", "Общая шероховатость: знак в"),
    ("/help/009/name", "углу листа на всю деталь."),
    ("/help/010/name", "Отверстие и позиция: сначала"),
    ("/help/011/name", "щёлкните в модели по"),
    ("/help/012/name", "отверстию или грани детали."),
    ("/help/013/name", "Позиции: поставьте штатные"),
    ("/help/014/name", "выноски на чертеже, затем"),
    ("/help/015/name", "«Оформить позиции». Номер"),
    ("/help/016/name", "потом таскайте мышью."),
    ("/help/017/name", "Спецификация: делается из"),
    ("/help/018/name", "сборки. Раздел детали: куда"),
    ("/help/019/name", "она в ней попадёт."),
    ("/help/020/name", "Диаметры по ГОСТ: нажмите"),
    ("/help/021/name", "ещё раз после изменения"),
    ("/help/022/name", "модели или переноса числа."),
    ("/help/023/name", "Галочка «Покупные не сечь»:"),
    ("/help/024/name", "стандартные и прочие"),
    ("/help/025/name", "изделия на разрезах целые."),
    ("/help/026/name", "Местный разрез: щёлкните в"),
    ("/help/027/name", "модели по отверстию."),
    ("/help/028/name", "Ещё раз: убрать разрез."),
];

fn wrap(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.lines() {
        let start = lines.len();
        for word in paragraph.split_whitespace() {
            match lines[start..].last_mut() {
                Some(line) if line.chars().count() + word.chars().count() < WIDTH => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_string()),
            }
        }
    }
    lines
}

fn datum(path: String, text: &str) -> Datum {
    Datum {
        path,
        value: PanelValue::Text(text.to_string()),
    }
}

/// Номер действия, по строке которого щёлкнули: сообщение встаёт на её место. Список панели
/// остаётся там, куда его пролистали, и сообщение в начале списка было бы не видно.
pub static CLICKED: AtomicUsize = AtomicUsize::new(NOT_CLICKED);

/// Команду запустили не щелчком по строке (например, из окна): сообщение встаёт в начало.
const NOT_CLICKED: usize = usize::MAX;

/// Имя записи действия по его номеру в списке.
pub fn action(at: usize) -> Option<&'static str> {
    let prefix = format!("/do/1{at:02}-");
    ROWS.iter()
        .find_map(|(path, _)| path.strip_prefix(&prefix)?.strip_suffix("/name"))
}

/// Заполняет списки панели; сообщение, если есть, встаёт перед выбранным действием
/// (`!` и `#` по алфавиту раньше имён записей). Первая строка сообщения после щелчка стоит там,
/// где была кнопка, поэтому она помечена `!` и щелчок по ней повторяет действие: иначе второе
/// нажатие на том же месте ничего не делало бы.
pub fn fill(message: &str) {
    let mut rows = Vec::with_capacity(ROWS.len() + 16);
    for (path, text) in ROWS {
        rows.push(datum(path.to_string(), text));
    }
    if !message.is_empty() {
        let at = CLICKED.load(Ordering::Relaxed);
        let clicked = at != NOT_CLICKED;
        let at = if clicked { at } else { 0 };
        for (i, line) in wrap(message).iter().enumerate() {
            let mark = if clicked && i == 0 { '!' } else { '#' };
            rows.push(datum(format!("/do/1{at:02}-{mark}{i:02}/name"), line));
        }
    }
    // Галочка над списком: очистка панели стирает и её.
    rows.push(Datum {
        path: "/opt/uncut".to_string(),
        value: PanelValue::Flag(crate::commands::uncut_enabled()),
    });
    // Панели может не быть (запуск без окна): тогда остаётся только сообщение SolidCraft.
    let _ = ui::set_data("gost", &rows);
}

/// Повторяет сообщение в панели «ГОСТ»: при нажатии в панели SolidCraft всплывающее окно
/// не показывает, только кладёт текст в список сообщений.
fn show(text: &str) {
    let _ = ui::clear_data("gost");
    fill(text);
}

static MUTED: AtomicBool = AtomicBool::new(false);

/// Выполняет шаг без его сообщений: кнопка из нескольких шагов говорит один раз.
pub fn quiet<T>(step: impl FnOnce() -> T) -> T {
    let before = MUTED.swap(true, Ordering::Relaxed);
    let result = step();
    MUTED.store(before, Ordering::Relaxed);
    result
}

/// Выполняет команду SolidCraft. Команда должна быть названа в `package/plugin.json`.
pub fn run(command: &str, args: Value) -> Result<Value, PluginError> {
    let reply = commands::run(command, &args.to_string())?;
    serde_json::from_str(&reply).map_err(|e| invalid(command, e))
}

pub fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.into(),
        reason: reason.to_string(),
    })
}
