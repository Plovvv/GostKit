# Плагин GostKit

Тонкая оболочка WebAssembly для SolidCraft 0.71.0. Что делают кнопки, для человека: [docs/USAGE.md](../../../docs/USAGE.md).
Сборка, проверка и выпуск: [docs/DEVELOPMENT.md](../../../docs/DEVELOPMENT.md).

## Сборка

Нужен только Rust из `rust-toolchain.toml` в корне (с целью `wasm32-unknown-unknown`). Из этой папки:

```
cargo run -p pack
solidcraft-cli plugin check target/dist/gostkit
solidcraft-cli plugin test target/dist/gostkit --require-cases
```

`pack` собирает плагин и кладёт `target/dist/gostkit/` (для проверки) и `target/dist/gostkit.zip`, а в Windows ещё
папку `target/dist/GostKit-setup/` и архив выпуска `target/dist/GostKit-ВЕРСИЯ-windows.zip`.

## Установка только плагина

Для человека есть установщик (см. [README](../../../README.md)). Для разработки: настройки SolidCraft, раздел
«Плагины», выбрать `gostkit.zip`. Шрифт и шаблоны так не ставятся. Плагин просит читать папку `templates`
(нужна «Спецификации») и возможность `design@0.1` (обновлять панель при изменении документа).

## Обновление

- SolidCraft сам видит новые выпуски (`updates.github` в `plugin.json`) и ставит на карточке
  плагина в настройках кнопку **Update to …**. Она обновляет только плагин.
- `gostkit-update.exe` (ставится программой установки, запускается планировщиком раз в час,
  спрашивает GitHub не чаще раза в сутки) показывает окно о новой версии. После согласия
  скачивает `GostKit-ВЕРСИЯ-windows.zip`, сверяет SHA-256, ждёт, пока SolidCraft закроют, и ставит всё:
  плагин, шрифт, шаблоны. Изменённые шаблоны остаются рядом копией `.bak`.

Проба без выпуска на GitHub: `gostkit-update.exe --now --root ПАПКА --release file:///…/release.json`.

Обе проверки видят только опубликованный выпуск без пометки «pre-release». Как выпускать:
[docs/DEVELOPMENT.md](../../../docs/DEVELOPMENT.md#выпуск).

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

## Источники типовых фраз

Фразы свои; ГОСТ нужны для обозначений. Проверено 25.12.2026 по открытым каталогам,
не по официальному фонду Росстандарта.

| Что | Итог | Источник |
|---|---|---|
| ГОСТ 30893.2-2002 | запись «Общие допуски ГОСТ 30893.2-mK» по п. 7.2 | [текст](https://meganorm.ru/mega_doc/norm/gost_gosudarstvennyj-standart/4/gost_30893_2-2002_iso_2768-2-89_mezhgosudarstvennyy_standart.html) |
| ГОСТ 9.032-74 | заменён на ГОСТ 35094-2024 с 01.02.2025; запись «Эмаль ПФ-115 серая.IV.У1» по разделу 6 | [ГОСТ 35094-2024](https://meganorm.ru/mega_doc/norm_update_04112024/gost_gosudarstvennyj-standart/0/gost_35094-2024_mezhgosudarstvennyy_standart_pokrytiya.html) |
| ГОСТ 9.306-85 | замены не найдено; «Хим.Окс.прм», «Ц9.хр», «Ан.Окс.нхр» составлены по его правилам | [текст](https://files.stroyinf.ru/Data2/1/4294850/4294850369.htm) |
| ГОСТ 9.402-2004 | замены не найдено | [каталог](https://meganorm.ru/mega_doc/norm/gost_gosudarstvennyj-standart/4/gost_9_402-2004_mezhgosudarstvennyy_standart_edinaya_sistema.html) |
| ГОСТ 25346 | действующая редакция 2013 года | [каталог](https://meganorm.ru/mega_doc/norm/gost_gosudarstvennyj-standart/3/gost_25346-2013_ISO_286-1_2010_mezhgosudarstvennyy_standart.html) |
| ГОСТ 5264-80, 14771-76 | числятся действующими | [список](https://meganorm.ru/mega_doc/norm/gost_gosudarstvennyj-standart_7.html) |
| ГОСТ 3212-92, 8479-70 | замены не найдено, только по поиску | files.stroyinf.ru, meganorm.ru |

Не проверены: ГОСТ 9.014 (в тексте фраз его нет) и запись «ГОСТ 30893.1-m» в пункте об отклонениях.
