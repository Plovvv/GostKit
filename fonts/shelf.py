"""Знаки позиций на полке в шрифте GostKit (ГОСТ 2.316-2008: надпись на полке линии-выноски).

Выноска это примечание SolidCraft, своей полки у него нет: полку рисуют сами знаки. Всё в личной
области Юникода, высоты в единицах шрифта (цифра 1400, строка 2200).

    python fonts/shelf.py fonts/GostKitTypeA75-Regular.ttf

U+E000..E009  цифры на полке одной ширины
U+E00A        отрезок полки без цифры (половина цифры)
U+E00C, E00D  черта вверх к соседней полке у левого и у правого конца (общая выноска)
U+E00E        пустая строка
U+E00F        точка на конце линии внутри детали
U+E010..E01F  невидимые шестнадцатеричные цифры: в них записано, о какой детали номер

Середина полки на 400 ниже строки: ровно там SolidCraft кончает линию примечания из двух строк.
Крайние отрезки выступают на 290 за свою ширину и перекрывают зазор 1 мм, который SolidCraft
оставляет между текстом и линией (с запасом для высоты 5 мм, при 7 мм выступ чуть больше).
"""

import math
import sys

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

SHELF, LINE, PITCH = -400, 60, 2200
DIGIT, SPACER, OVER = 800, 400, 290


def box(pen, x0, y0, x1, y1):
    pen.moveTo((x0, y0))
    pen.lineTo((x0, y1))
    pen.lineTo((x1, y1))
    pen.lineTo((x1, y0))
    pen.closePath()


def shelf(pen, left, right):
    box(pen, left, SHELF - LINE // 2, right, SHELF + LINE // 2)


def add(path):
    font = TTFont(path)
    order = font.getGlyphOrder()
    glyf, hmtx = font["glyf"], font["hmtx"]
    cmap = font.getBestCmap()
    glyphs = font.getGlyphSet()
    made = {}
    for digit in range(10):
        source = cmap[ord(str(digit))]
        recording = DecomposingRecordingPen(glyphs)
        glyphs[source].draw(recording)
        pen = TTGlyphPen(None)
        move = (DIGIT - hmtx[source][0]) // 2
        recording.replay(TransformPen(pen, (1, 0, 0, 1, move, 0)))
        shelf(pen, -10, DIGIT + 10)
        made[0xE000 + digit] = (pen.glyph(), DIGIT)
    pen = TTGlyphPen(None)
    shelf(pen, -OVER, SPACER + OVER)
    made[0xE00A] = (pen.glyph(), SPACER)
    for code, x in ((0xE00C, -OVER), (0xE00D, OVER - LINE)):
        pen = TTGlyphPen(None)
        box(pen, x, SHELF - LINE // 2, x + LINE, SHELF + PITCH + LINE // 2)
        made[code] = (pen.glyph(), 0)
    # Точка 1,5 мм (при высоте 7) посередине примечания из одной строки.
    pen = TTGlyphPen(None)
    ring = [
        (round(SPACER / 2 + 162 * math.cos(-k * math.pi / 4)), round(700 + 162 * math.sin(-k * math.pi / 4)))
        for k in range(8)
    ]
    pen.qCurveTo(*ring, None)
    pen.closePath()
    made[0xE00F] = (pen.glyph(), SPACER)
    for code in [0xE00E, *range(0xE010, 0xE020)]:
        made[code] = (TTGlyphPen(None).glyph(), 0)
    for code, (glyph, advance) in made.items():
        name = f"uni{code:04X}"
        if name not in order:
            order.append(name)
        glyf.glyphs[name] = glyph
        glyph.recalcBounds(glyf)
        hmtx[name] = (advance, getattr(glyph, "xMin", 0))
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap[code] = name
    font.setGlyphOrder(order)
    glyf.glyphOrder = order
    font["maxp"].numGlyphs = len(order)
    font.save(path)


if __name__ == "__main__":
    for target in sys.argv[1:]:
        add(target)
