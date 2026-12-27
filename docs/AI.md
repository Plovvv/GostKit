# GostKit и ИИ: как ИИ сам строит и оформляет по ГОСТ

Отдельный сервер не нужен. SolidCraft сам умеет работать с ИИ по MCP, а все кнопки GostKit
появляются у ИИ как инструменты `gostkit.*`. Значит, подключённый ИИ может и построить деталь,
и сделать чертёж, и оформить его.

Проверено 27.12.2026 на SolidCraft 0.71.0 без окна: деталь и сборка из двух деталей.

## Подключить

1. Поставьте SolidCraft и GostKit, как обычно.
2. Подключите ИИ-программу (Claude Desktop, Claude Code, Cursor, opencode):

   ```powershell
   solidcraft-cli mcp setup
   ```

3. Чтобы ИИ работал в открытом окне и вы видели, что он делает, включите в SolidCraft:
   «Настройки» → Assistant → Agents through MCP → Let AI agents connect.
   Без этого ИИ работает в фоне, без окна.
4. Чтобы ИИ мог брать шаблоны ГОСТ, добавьте в настройку MCP вашей ИИ-программы после `"mcp"`
   два аргумента (путь напишите полностью):

   ```json
   "args": ["mcp", "--allow-path", "C:\\Users\\ИМЯ\\AppData\\Local\\GostKit"]
   ```

Для своих программ (API): `solidcraft-cli mcp --http 127.0.0.1:ПОРТ` (MCP по HTTP) или пакет
`solidcraft` для Python. Подробности в документации SolidCraft, `docs/mcp.md` и `docs/python-api.md`.

## Что сказать ИИ

Дальше текст для ИИ: дайте ему этот файл.

### Правила

- Строить командами SolidCraft (`run_script`, `batch`), оформлять инструментами `gostkit.*`.
- Ответ инструмента GostKit читайте по `messages`: там же пишется, чего не хватило. Уровень `warn`
  бывает и у удачного действия.
- Всё, что человек щёлкает мышью, выбирается командой `select.set`. Пункт `item` техтребований для
  своего текста: `"own"`.
- Чертёж создавайте только из шаблона GostKit:
  `drawing.create {"template": "<LOCALAPPDATA>\\GostKit\\templates\\gost-a4.json", "reply": "short"}`
  (`gost-a3.json` … `gost-a0.json`, книжные с `-portrait`). Ответ даёт `sheets[0].id` для видов.
- Шероховатость, подпись отверстия и позиция ставятся только на вид, где грань или отверстие видны.
  Сначала виды (`drawing.view.base` с `sheet`, `view`, `position_mm`, `scale`), потом обозначения.
- Команды GostKit с чертежом идут 10–40 секунд. Не повторяйте вызов, пока нет ответа.
- Проверяйте результат картинкой: `drawing.export {"sheet": …, "format": "png", "path": …}`.

### Деталь

1. Построить модель, вырастить отверстия (`solid.hole`).
2. `drawing.create`, затем виды.
3. `gostkit.title-block {"name", "designation", "material", "developer", …}`. Пустое поле не меняется.
   `mass` не передавайте: GostKit считает массу сам.
4. `gostkit.requirements {"item": "own", "own": "Острые кромки притупить."}`, по пункту за вызов.
5. Шероховатость грани: `select.set {"items": [{"type": "face", "body": "Plate", "point": [x, y, z]}]}`,
   затем `gostkit.roughness {"value": "Ra 1,6"}`. Общая в углу листа: `gostkit.roughness-common`.
6. Подпись отверстия: `select.set` с `"type": "edge"` и точкой на кромке, затем `gostkit.hole-label`.

### Сборка

1. Каждая деталь: `component.create {"name"}`, построить, `component.activate {"component": 0}`.
2. `component.list` даёт id деталей. Они идут не подряд.
3. Каждой детали: `gostkit.spec-section {"component": "<id>", "section": "Детали"}`.
   Наименование и обозначение детали: `gostkit.title-block {"component": "<id>", …}`.
4. `gostkit.spec {"assembly_drawing": "A3", "number_items": true}` делает чертёж «Спецификация».
   `assembly_drawing` только вписывает строку «Сборочный чертеж», сам чертёж не создаётся.
   Если открыт пустой чертёж в рамке ГОСТ, спецификация займёт его: сборочный создавайте после неё.
5. Сборочный чертёж: `drawing.create` из `gost-a3.json`, вид, `gostkit.title-block`.
6. Позиции: для каждой детали `select.set` с гранью этой детали, затем `gostkit.position`.

### Кнопки и инструменты

| Инструмент | Что нужно перед вызовом |
|---|---|
| `gostkit.title-block`, `gostkit.requirements` | ничего |
| `gostkit.roughness` | выбранная грань и вид |
| `gostkit.hole-label` | выбранное отверстие и вид с торца |
| `gostkit.position` | выбранная деталь, номер из спецификации, вид |
| `gostkit.spec` | сборка и разделы деталей |
| `gostkit.apply` | чертёж в рамке ГОСТ; может идти больше минуты |
| `gostkit.open-*`, `gostkit.show-panel`, `gostkit.pick` | только для окна, ИИ не нужны |

## Чего пока нет

- ИИ не видит список материалов и готовых фраз техтребований: он пишет свой текст и марку словами.
- Без окна проверены основная надпись, технические требования, шероховатость, подпись отверстия,
  спецификация, позиции и `apply`. Диаметры, лист изменений, ведомость покупных и титульный лист
  этим путём ещё не проходили.
- Работа в открытом окне не проверялась, только фоновая.
