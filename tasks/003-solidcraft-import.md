---
id: 003
title: Чтение состава и свойств из SolidCraft
status: open
depends:
owns: crates/gost-solidcraft/src/bom_import.rs, crates/gost-solidcraft/tests, crates/gost-solidcraft/plugin/README.md
---

## Что сделать
Разобрать JSON ответов команд SolidCraft `assembly.bom` (`levels: "all"`) и
`component.metadata` в `gost_model::Assembly`.

- `part_number` это обозначение, `description` наименование, `material` материал.
- Раздел, формат, зону и примечание брать из свободных свойств (`properties`).
  Названия ключей выбрать и описать в `crates/gost-solidcraft/plugin/README.md`.
- Чего нет, то остаётся пустым.
- `serde_json` уже подключён.

## Готово, когда
Тесты на сохранённых настоящих ответах SolidCraft (на своей тестовой сборке) дают
верный состав и количества.
