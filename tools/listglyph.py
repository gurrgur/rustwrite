#!/usr/bin/env python3
"""List a glyph program's instructions with indices. Usage: listglyph.py font char [from to]"""
import sys
from fontTools.ttLib import TTFont
f = TTFont(sys.argv[1]); name = f.getBestCmap()[ord(sys.argv[2])]
asm = f["glyf"][name].program.getAssembly()
ins, cur = [], []
for line in asm:
    tok = line.split("\t")[0].strip()
    if tok and tok[0].isalpha():
        if cur: ins.append(cur)
        cur = [tok]
    else:
        cur.append(tok)
if cur: ins.append(cur)
a = int(sys.argv[3]) if len(sys.argv) > 3 else 0
b = int(sys.argv[4]) if len(sys.argv) > 4 else len(ins)
for i in range(a, min(b, len(ins))):
    print(i, " ".join(ins[i])[:160])
