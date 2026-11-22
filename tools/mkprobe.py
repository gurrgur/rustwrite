#!/usr/bin/env python3
"""Build a tiny TrueType font for probing a rasterizer's hinting.

Glyph 1 ("A", U+0041) is made of axis-aligned rectangles given in design
units (upem 2048), and carries the given glyph program. Usage:

    mkprobe.py out.ttf --rect 300,0,500,1400 [--rect ...] \
        --glyph 'SVTCA[1] PUSHB[] 0 MDAP[1]' [--prep '...'] [--fpgm '...'] \
        [--cvt 200,300] [--advance 1000] [--gasp 15]

Instructions use fontTools assembly. Point numbering: each rectangle adds
four points, bottom-left, top-left, top-right, bottom-right (clockwise in
y-up font space).
"""
import argparse

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables import ttProgram


def program(text):
    p = ttProgram.Program()
    p.fromAssembly(text.replace(";", "\n"))
    return p


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--rect", action="append", default=[])
    ap.add_argument("--glyph", default="")
    ap.add_argument("--prep", default="")
    ap.add_argument("--fpgm", default="")
    ap.add_argument("--cvt", default="")
    ap.add_argument("--advance", type=int, default=1200)
    ap.add_argument("--lsb", type=int, default=None)
    ap.add_argument("--gasp", type=int, default=15)
    ap.add_argument("--gaspver", type=int, default=1)
    ap.add_argument("--flags", type=int, default=0x000B)
    a = ap.parse_args()

    fb = FontBuilder(2048, isTTF=True)
    fb.setupGlyphOrder([".notdef", "A"])
    fb.setupCharacterMap({0x41: "A"})
    pen = TTGlyphPen(None)
    xmin = 10**9
    for r in a.rect or ["300,0,500,1400"]:
        x0, y0, x1, y1 = map(int, r.split(","))
        xmin = min(xmin, x0)
        pen.moveTo((x0, y0))
        pen.lineTo((x0, y1))
        pen.lineTo((x1, y1))
        pen.lineTo((x1, y0))
        pen.closePath()
    glyph = pen.glyph()
    glyph.program = program(a.glyph)
    empty = TTGlyphPen(None).glyph()
    empty.program = program("")
    fb.setupGlyf({".notdef": empty, "A": glyph})
    lsb = xmin if a.lsb is None else a.lsb
    fb.setupHorizontalMetrics({".notdef": (1000, 0), "A": (a.advance, lsb)})
    fb.setupHorizontalHeader(ascent=1800, descent=-400)
    fb.setupNameTable({"familyName": "Probe", "styleName": "Regular"})
    fb.setupOS2(sTypoAscender=1800, sTypoDescender=-400, usWinAscent=1800, usWinDescent=400)
    fb.setupPost()
    fb.font["head"].flags = a.flags
    fb.setupMaxp()
    m = fb.font["maxp"]
    m.maxZones = 2
    m.maxTwilightPoints = 16
    m.maxStorage = 64
    m.maxFunctionDefs = 64
    m.maxInstructionDefs = 0
    m.maxStackElements = 256
    m.maxSizeOfInstructions = 1024
    if a.fpgm:
        fb.font["fpgm"] = newTable("fpgm")
        fb.font["fpgm"].program = program(a.fpgm)
    if a.prep:
        fb.font["prep"] = newTable("prep")
        fb.font["prep"].program = program(a.prep)
    if a.cvt:
        fb.font["cvt "] = newTable("cvt ")
        import array
        fb.font["cvt "].values = array.array("h", [int(v) for v in a.cvt.split(",")])
    gasp = newTable("gasp")
    gasp.version = a.gaspver
    gasp.gaspRange = {0xFFFF: a.gasp}
    fb.font["gasp"] = gasp
    fb.save(a.out)


if __name__ == "__main__":
    main()
