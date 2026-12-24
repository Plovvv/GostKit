//! «О GostKit»: проверка, что плагин установлен и отвечает.

use serde_json::{Value, json};

pub fn run() -> Value {
    let version = env!("CARGO_PKG_VERSION");
    let message = format!("GostKit {version} работает. Команды ЕСКД появятся в кнопке «ГОСТ».");
    crate::host::say(&message);
    json!({ "version": version, "message": message })
}
