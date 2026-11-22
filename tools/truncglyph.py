#!/usr/bin/env python3
"""Copy a font with one glyph's program cut to its first K instructions
(pushes count as instructions). Usage: truncglyph.py in.ttf char K out.ttf"""
import sys
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables import ttProgram

src, ch, k, out = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
f = TTFont(src)
name = f.getBestCmap()[ord(ch)]
g = f["glyf"][name]
asm = g.program.getAssembly()
# group into instructions: an opcode line followed by its push operands
ins, cur = [], []
for line in asm:
    tok = line.split("\t")[0].strip()
    if tok and (tok[0].isalpha()):
        if cur:
            ins.append(cur)
        cur = [line]
    else:
        cur.append(line)
if cur:
    ins.append(cur)
keep = [l for i in ins[:k] for l in i]
p = ttProgram.Program()
p.fromAssembly("\n".join(keep))
g.program = p
f.save(out)
print(len(ins))
