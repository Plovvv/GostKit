"""Наклонный чертёжный шрифт типа А (ГОСТ 2.304-81, п. 2.1: наклон около 75° к строке).

Берёт OpenGost Type A (SIL OFL 1.1) и наклоняет все знаки. Наклон задаётся углом к строке:
75 по ГОСТ, 70 как на чертежах из КОМПАСа. Лицензия не даёт называть изменённый шрифт
именем OpenGost, поэтому имя своё.

    python fonts/slant.py OpenGostTypeA-Regular.ttf 75
    python fonts/slant.py OpenGostTypeA-Regular.ttf 70

Нужен пакет fontTools.
"""

import math
import os
import sys

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

import shelf

# Знак диаметра как на чертежах: круглый кружок и косая черта (ГОСТ 2.304-81). У OpenGost это
# прописная «Ø» высотой с цифру, на чертеже она читается как вытянутая буква.
# Единицы шрифта: высота цифры 1400, толщина линии 100.
SIGN = ("Oslash", "uni2300")
RADIUS, LINE, CENTRE, BEARING = 390, 100, 640, 90


def ring(pen, radius, turn):
    """Окружность из восьми квадратичных дуг; `turn` -1 по часовой (снаружи), 1 против."""
    far = radius / math.cos(math.pi / 8)
    x = BEARING + RADIUS
    points = [
        (
            round(x + far * math.cos(turn * (k + 0.5) * math.pi / 4)),
            round(CENTRE + far * math.sin(turn * (k + 0.5) * math.pi / 4)),
        )
        for k in range(8)
    ]
    pen.qCurveTo(*points, None)
    pen.closePath()


def diameter_sign():
    """Знак без наклона: наклон он получает вместе со всеми знаками."""
    pen = TTGlyphPen(None)
    ring(pen, RADIUS, -1)
    ring(pen, RADIUS - LINE, 1)
    # Черта от строки до 1300, после наклона идёт под углом около 55°.
    x, run, width = BEARING + RADIUS, 560, 108
    low, high = x - (run + width) // 2, x + (run - width) // 2
    pen.moveTo((low, 0))
    pen.lineTo((high, 1300))
    pen.lineTo((high + width, 1300))
    pen.lineTo((low + width, 0))
    pen.closePath()
    return pen.glyph()


def main(source, angle):
    family = f"GostKit Type A {angle}"
    target = os.path.join(os.path.dirname(__file__), family.replace(" ", "") + "-Regular.ttf")
    lean = math.tan(math.radians(90 - int(angle)))
    font = TTFont(source)
    glyf = font["glyf"]
    for name in SIGN:
        glyf[name] = diameter_sign()
        glyf[name].recalcBounds(glyf)
        font["hmtx"][name] = (2 * (BEARING + RADIUS), glyf[name].xMin)
    glyphs = font.getGlyphSet()
    # Наклон вокруг середины прописной буквы: надпись не уезжает вбок при центровке.
    shift = -lean * font["OS/2"].sCapHeight / 2
    drawn = {}
    for name in font.getGlyphOrder():
        recording = DecomposingRecordingPen(glyphs)
        glyphs[name].draw(recording)
        pen = TTGlyphPen(None)
        recording.replay(TransformPen(pen, (1, 0, lean, 1, shift, 0)))
        drawn[name] = pen.glyph()
    for name, glyph in drawn.items():
        glyf[name] = glyph
        glyph.recalcBounds(glyf)
        advance = font["hmtx"][name][0]
        font["hmtx"][name] = (advance, getattr(glyph, "xMin", 0))
    for table in ("fpgm", "prep", "cvt ", "hdmx", "LTSH", "VDMX", "DSIG"):
        if table in font:
            del font[table]
    font["post"].italicAngle = float(int(angle) - 90)
    font["hhea"].caretSlopeRise = 1000
    font["hhea"].caretSlopeRun = round(1000 * lean)
    names = font["name"]
    note = names.getDebugName(0) or ""
    for number in (1, 3, 4, 6, 16, 17, 18, 21, 22):
        names.removeNames(nameID=number)
    for number, value in (
        (0, f"{note} Slanted to {angle} degrees for GostKit, 2026."),
        (1, family),
        (2, "Regular"),
        (3, f"{family} 1.0"),
        (4, family),
        (6, family.replace(" ", "")),
    ):
        names.setName(value, number, 3, 1, 0x409)
    font.save(target)
    shelf.add(target)


if __name__ == "__main__":
    main(*sys.argv[1:3])
