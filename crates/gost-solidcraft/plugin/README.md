# Плагин GostKit

Тонкая оболочка WebAssembly для SolidCraft 0.70.0. Добавляет в группу «Плагины» на вкладке «Модель»
кнопку **ГОСТ**. Пока в ней одна команда, «О GostKit»: она отвечает сообщением, что плагин работает.

## Сборка

Нужен только Rust из `rust-toolchain.toml` в корне (с целью `wasm32-unknown-unknown`). Из этой папки:

```
cargo run -p pack
solidcraft-cli plugin check target/dist/gostkit
solidcraft-cli plugin test target/dist/gostkit --require-cases
```

`pack` собирает плагин и кладёт `target/dist/gostkit/` (для проверки) и `target/dist/gostkit.zip`.

## Установка

В SolidCraft: настройки, раздел «Плагины», кнопка установки плагина, выбрать `gostkit.zip`, подтвердить.
Плагину не нужны ни файлы, ни дополнительные права.

## Новая команда

1. Модуль в `src/commands/`, строка в `commands::run`.
2. В `package/plugin.json`: запись в `entries`, имя в `ribbon_groups`, используемые команды SolidCraft
   в `commands`.
3. Тест в `package/tests/`.

По умолчанию запуску доступно 256 вызовов команд SolidCraft. Если нужно больше, плагин просит это в
`limits.host_calls`, а пользователь поднимает предел в настройках.

Сообщение пользователю показывает `host::say`: оно уходит с уровнем `warn`, потому что уровень `info`
SolidCraft в строке состояния не выводит.

`wit/plugin.wit` скопирован из SolidCraft (`crates/craft-plugin/wit/plugin.wit`, MIT OR Apache-2.0)
без изменений. Авторы и текст лицензии: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
