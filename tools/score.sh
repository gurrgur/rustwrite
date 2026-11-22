#!/bin/sh
# Mean mask difference against the oracle over a set of fonts and modes.
# Usage: tools/score.sh [fonts...]   (env passes through, e.g. RW_MS_COMPAT=1)
here=$(dirname "$0")
bin=$here/../target/release/examples/oracle_diff
dir=${RUSTWRITE_FONT_DIR:-/usr/share/fonts/TTF}
fonts=${*:-"Arial.TTF Times.TTF cour.ttf Verdana.TTF Georgia.TTF Segoe-UI-Variable-Static-Text.ttf"}
sum=0; n=0
for f in $fonts; do
    line="$f:"
    for m in "5 0" "4 1"; do
        set -- $m
        v=$($bin --font "$dir/$f" --mode $1 --aa $2 | tail -1 | cut -d' ' -f2)
        line="$line m$1/aa$2 $v"
        sum=$(awk "BEGIN{print $sum + $v}"); n=$((n + 1))
    done
    echo "$line"
done
awk "BEGIN{printf \"SCORE %.3f\\n\", $sum / $n}"
