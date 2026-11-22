#!/usr/bin/env python3
"""Copy a font, replacing one glyph's program, optionally dropping tables.
Usage: injectglyph.py in.ttf char 'ASM; ...' out.ttf [drop-tag ...]"""
import sys
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables import ttProgram

src, ch, asm, out = sys.argv[1:5]
f = TTFont(src)
name = f.getBestCmap()[ord(ch)]
p = ttProgram.Program()
p.fromAssembly(asm.replace(";", "\n"))
f["glyf"][name].program = p
for tag in sys.argv[5:]:
    if tag == "prep-empty":
        f["prep"].program = ttProgram.Program(); f["prep"].program.fromAssembly("")
    elif tag in f:
        del f[tag]
f.save(out)
