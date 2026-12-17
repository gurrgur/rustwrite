#!/bin/sh
set -eu

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cc $(pkg-config --cflags freetype2) interposer/tests/ftdump.c \
    -o "$work/ftdump" $(pkg-config --libs freetype2)
font=$(fc-match -f '%{file}' 'DejaVu Sans')
RUSTWRITE_LOG=1 rustwrite-run "$work/ftdump" "$font" 24 0 Rustwrite \
    >"$work/glyphs" 2>"$work/log"
if ! grep -Eq '^rustwrite: glyph [0-9]+ at .* (gray|lcd) ->' "$work/log"; then
    printf '%s\n' 'rustwrite did not replace any glyphs' >&2
    cat "$work/log" >&2
    exit 1
fi
