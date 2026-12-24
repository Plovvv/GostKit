"""Наклонный чертёжный шрифт типа Б (ГОСТ 2.304-81, п. 2.1: наклон около 75°).

Берёт OpenGost Type B (SIL OFL 1.1) и наклоняет все знаки на 15 градусов от вертикали.
Лицензия не даёт называть изменённый шрифт именем OpenGost, поэтому имя своё.

    python fonts/slant.py OpenGostTypeB-Regular.ttf fonts/GostKitTypeBSlanted-Regular.ttf

Нужен пакет fontTools.
"""

import math
import sys

from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

FAMILY = "GostKit Type B Slanted"
LEAN = math.tan(math.radians(15))


def main(source, target):
    font = TTFont(source)
    glyphs = font.getGlyphSet()
    glyf = font["glyf"]
    # Наклон вокруг середины прописной буквы: надпись не уезжает вбок при центровке.
    shift = -LEAN * font["OS/2"].sCapHeight / 2
    drawn = {}
    for name in font.getGlyphOrder():
        recording = DecomposingRecordingPen(glyphs)
        glyphs[name].draw(recording)
        pen = TTGlyphPen(None)
        recording.replay(TransformPen(pen, (1, 0, LEAN, 1, shift, 0)))
        drawn[name] = pen.glyph()
    for name, glyph in drawn.items():
        glyf[name] = glyph
        glyph.recalcBounds(glyf)
        advance = font["hmtx"][name][0]
        font["hmtx"][name] = (advance, getattr(glyph, "xMin", 0))
    for table in ("fpgm", "prep", "cvt ", "hdmx", "LTSH", "VDMX", "DSIG"):
        if table in font:
            del font[table]
    font["post"].italicAngle = -15.0
    font["hhea"].caretSlopeRise = 1000
    font["hhea"].caretSlopeRun = round(1000 * LEAN)
    names = font["name"]
    note = names.getDebugName(0) or ""
    for number in (1, 3, 4, 6, 16, 17, 18, 21, 22):
        names.removeNames(nameID=number)
    for number, value in (
        (0, f"{note} Slanted by 15 degrees for GostKit, 2026."),
        (1, FAMILY),
        (2, "Regular"),
        (3, f"{FAMILY} 1.0"),
        (4, FAMILY),
        (6, FAMILY.replace(" ", "")),
    ):
        names.setName(value, number, 3, 1, 0x409)
    font.save(target)


if __name__ == "__main__":
    main(*sys.argv[1:3])
