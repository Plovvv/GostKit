# Разработка GostKit

Для людей и ИИ-агентов. Правила работы с задачами: [AGENTS.md](../AGENTS.md).

## Что где лежит

| Папка | Что там |
|---|---|
| `crates/gost-model` | общий формат: изделия, состав, ссылки на ГОСТ, таблицы |
| `crates/gost-core` | правила ГОСТ без привязки к САПР (есть тесты) |
| `crates/gost-solidcraft` | переходник к SolidCraft: шаблоны рамок, профиль, разбор состава |
| `crates/gost-solidcraft/plugin` | плагин WebAssembly (кнопки) и упаковщик `pack`, отдельное рабочее пространство Cargo |
| `crates/gost-setup` | установщик для Windows `gostkit-setup.exe` и проверка обновлений `gostkit-update.exe` |
| `templates/` | готовые рамки и основные надписи |
| `fonts/` | чертёжный шрифт, скрипт `slant.py` делает его из OpenGost |
| `data/` | материалы и крепёж с источниками |

## Что нужно

- [Rust](https://rustup.rs): версия из `rust-toolchain.toml` поставится сама, нужна цель `wasm32-unknown-unknown`.
- SolidCraft **0.71.0** и его `solidcraft-cli` ([загрузка](https://github.com/tangency-labs/solidcraft/releases/tag/v0.71.0)).

## Проверки

В корне:

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Плагин (из `crates/gost-solidcraft/plugin`, это отдельное пространство, корневые команды его не видят):

```
cargo fmt --all --check
cargo clippy -p gostkit-plugin --target wasm32-unknown-unknown -- -D warnings
cargo clippy -p pack -- -D warnings
cargo run -p pack
solidcraft-cli plugin check target/dist/gostkit
solidcraft-cli plugin test target/dist/gostkit --require-cases
```

Чтобы проверки не трогали ваши настройки SolidCraft, задайте `APPDATA`, `LOCALAPPDATA` и
`SOLIDCRAFT_SETTINGS_DIR` на временную папку. Если тест меряет текст (полки, диаметры), добавьте
`SOLIDCRAFT_FONT_DIRS=<репозиторий>/fonts`, иначе текст меряется другим шрифтом.

## Проверка в самой программе

Одних тестов мало: изменение проверяется в окне SolidCraft, а чертёж смотрится глазами. Запускайте отдельную
копию, не ту, в которой работает человек:

1. Поставьте в пробную папку: `gostkit-setup.exe --root ПАПКА --yes --solidcraft ПАПКА_SOLIDCRAFT`
   (настройки пробной копии должны уже быть: один раз откройте и закройте SolidCraft с переменными из п. 2).
2. Переменные: `APPDATA=ПАПКА\roaming`, `LOCALAPPDATA=ПАПКА\local`,
   `SOLIDCRAFT_SETTINGS_DIR=ПАПКА\roaming\SolidCraft\data` (обязательно, одних двух первых мало),
   `SOLIDCRAFT_RECOVERY_DIR=ПАПКА\recovery`, `SOLIDCRAFT_CONTROL_TOKEN` (64 шестнадцатеричных знака).
3. `solidcraft.exe --new-instance --control 47912`.
4. Управление по `127.0.0.1:47912`, строки JSON вида `{"id":1,"token":"…","method":"…","params":{…}}`:
   `ui.prefs {"language":"ru"}`, `engine.execute {"command":…,"params":…}`, `ui.click`, `ui.text`,
   `ui.scroll`, `ui.screenshot {"path":…}`. Команды плагина нажимайте в панели (`ui.click`): через
   `engine.execute` они требуют отдельного одобрения.

## Обновления

- `gostkit-update.exe` берёт последний выпуск GitHub, ждёт в нём архив `GostKit-ВЕРСИЯ-windows.zip` с одной
  папкой `GostKit-ВЕРСИЯ` и сверяет SHA-256, который GitHub пишет у файла.
- Кнопка самого SolidCraft (`updates.github` в `plugin.json`) берёт из того же выпуска `gostkit.zip`.
- Черновики и выпуски с пометкой «pre-release» обе проверки пропускают.
- Проба без выпуска: `gostkit-update.exe --now --root ПАПКА --release file:///…/release.json`. В `release.json`
  это поля `tag_name` и `assets` (`name`, `browser_download_url`, `digest` вида `sha256:…`).

## Пределы SolidCraft 0.71.0

Проверены на этой версии; с новой версией перепроверьте.

- Кнопки плагинов не попадают в ленту чертежа (только панель и меню «Файл»).
- Кнопки панели не прокручиваются, прокручиваются только списки, поэтому действия и справка сделаны списками.
- Список панели заполняет слушатель `design.changed` с запасом всего 1 000 000 fuel вместе с
  `ui-provider.describe`: новую кнопку добавляйте в `ROWS` (`src/host.rs`), не разбирайте там манифест.
- Сообщение плагина после нажатия в панели не всплывает, поэтому оно дублируется строкой в панели.
- Запись в журнал длиннее 1024 байт обрывает команду: `host::say` её обрезает.
- Команд плагина не больше 32: «Титульный лист» в панели открывает окно команды `title-page`.
- `document.metadata` считается правкой и недоступна из обработчика полей окна: набранное для
  титульного листа лежит в `user_storage`.
- У основной надписи формы 2а нет графы наименования: на следующие листы передаётся только обозначение.
- У окна команды нет многострочного поля, в тексте чертежа нет дроби.
- Плагин не выбирает линии чертежа и не может писать, пока не нажата кнопка.
- Стандартные виды берут проекцию и шрифт из настроек программы, а не из шаблона.
- Полки у радиального размера нет: полку диаметра плагин рисует отдельным обозначением.
- Исключить деталь из разреза нельзя.

## Выпуск

Черновик создаёт сценарий `.github/workflows/release.yml`, **публикует только автор проекта** (кнопка
«Publish release» на странице черновика).

1. Поднимите версию в `crates/gost-solidcraft/plugin/package/plugin.json` (из неё берётся имя архива),
   в `Cargo.toml` плагина и корня (тест проверяет, что номера совпадают), допишите раздел в `CHANGELOG.md`, поправьте номер в `README.md`.
2. Проверьте в программе: соберите архив (`cargo run -p pack`), поставьте из него в пробную копию, пройдите
   первый чертёж из README и удаление. Влейте всё в main.
3. Поставьте тег на main и отправьте его:

```
git tag vВЕРСИЯ origin/main
git push origin vВЕРСИЯ
```

4. Сценарий соберёт архив в Windows, прогонит тесты, поставит и удалит мод из этого архива в пустой папке и
   приложит архив, `gostkit.zip` и `SHA256SUMS.txt` к черновику. Покажите черновик автору. Черновик помечен
   «pre-release»: чтобы мод предложил эту версию тем, у кого он уже стоит, при публикации снимите пометку.

Пока черновик не опубликован, его можно удалить вместе с тегом и сделать заново.

## Что не кладётся в репозиторий

Тексты и сканы ГОСТ, чужие и рабочие чертежи и модели, фамилии, личные пути, ключи. Подробно: AGENTS.md.
