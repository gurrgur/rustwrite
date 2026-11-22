#!/bin/sh
# Finds the first instruction of a glyph program after which our mask
# differs from the oracle's. Usage: bisect_glyph.sh font.ttf char size [mode aa]
set -u
here=$(dirname "$0")
bin=$here/../target/release/examples/oracle_diff
font=$1; ch=$2; size=$3; mode=${4:-4}; aa=${5:-1}
tmp=${TMPDIR:-/tmp}/rw-bisect.$$
mkdir -p "$tmp"; trap 'rm -rf "$tmp"' EXIT
n=$(python3 "$here/truncglyph.py" "$font" "$ch" 0 "$tmp/t.ttf")
for k in $(seq 0 "$n"); do
    python3 "$here/truncglyph.py" "$font" "$ch" "$k" "$tmp/t.ttf" >/dev/null
    out=$($bin --font "$tmp/t.ttf" --text "$ch" --sizes "$size" --mode "$mode" --aa "$aa" | tail -1)
    case "$out" in
        *" 1 exact"*) ;;
        *) echo "first divergence after $k instructions: $out"; exit 0 ;;
    esac
done
echo "no divergence over $n instructions"
