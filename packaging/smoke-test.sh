#!/bin/sh
set -eu

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cc $(pkg-config --cflags freetype2) interposer/tests/ftdump.c \
    -o "$work/ftdump" $(pkg-config --libs freetype2)
font=$(fc-match -f '%{file}' 'Liberation Sans:style=Regular')
RUSTWRITE_CHECK_BOUNDS=1 RUSTWRITE_LOG=1 \
    rustwrite-run "$work/ftdump" "$font" 13 1 S \
    >"$work/glyphs" 2>"$work/log" || { cat "$work/log" >&2; exit 1; }
if ! grep -Eq '^rustwrite: glyph [0-9]+ at 13\.00 px lcd ->' "$work/log"; then
    printf '%s\n' 'rustwrite did not replace the LCD S glyph' >&2
    cat "$work/log" >&2
    exit 1
fi
