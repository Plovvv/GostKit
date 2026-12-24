---
id: 009
title: Плагин SolidCraft: спецификация одной кнопкой
status: open
depends: 003, 008
owns: crates/gost-solidcraft/plugin
---

## Что сделать
Компонент WebAssembly: читает сборку (задача 003), строит строки и листы (001, 008),
чертит их на листе и сообщает, получилось или нет, и что сделать. Как писать плагины:
`docs/book/src/dev/plugins.md` в репозитории SolidCraft. Ограничения: задача 008.

## Готово, когда
`solidcraft-cli plugin test` проходит на своей сборке, картинка листа приложена к PR.
