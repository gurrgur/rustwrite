#!/bin/sh
# Runs single-instruction probe fonts through the oracle and our library and
# reports, per case, how many sizes give identical grayscale-natural masks.
# Usage: tools/probe_suite.sh [filter]
set -u
here=$(dirname "$0")
bin=$here/../target/release/examples/oracle_diff
export RW_MS_COMPAT=${RW_MS_COMPAT:-1}
tmp=${TMPDIR:-/tmp}/rw-probe.$$
mkdir -p "$tmp"
trap 'rm -rf "$tmp"' EXIT
SIZES=9,10,11,12,13,14,15,16,18,20,24
total=0; good=0
case_() {
    name=$1; shift
    case "$name" in *${FILTER:-}*) ;; *) return ;; esac
    python3 "$here/mkprobe.py" "$tmp/p.ttf" "$@" >/dev/null 2>&1 || { echo "BUILD FAIL $name"; return; }
    for m in "4 1" "5 0"; do
        set -- $m
        out=$($bin --font "$tmp/p.ttf" --text A --sizes $SIZES --mode $1 --aa $2 | tail -1)
        ex=$(echo "$out" | sed 's/.* \([0-9]*\) exact.*/\1/')
        n=$(echo "$out" | sed 's/.*over \([0-9]*\) masks.*/\1/')
        total=$((total + n)); good=$((good + ex))
        printf '%-58s m%s: %s/%s\n' "$name" "$1" "$ex" "$n"
    done
}
FILTER=${1:-}
X="SVTCA[1]"
case_ "baseline"
case_ "MDAP[1] left"                --glyph "$X; PUSHB[] 0; MDAP[1]; PUSHB[] 1; MDAP[1]"
case_ "MDAP[1] left, RTHG"          --glyph "$X; RTHG[]; PUSHB[] 0; MDAP[1]; PUSHB[] 1; MDAP[1]"
case_ "MDAP[1] left, RDTG"          --glyph "$X; RDTG[]; PUSHB[] 0; MDAP[1]; PUSHB[] 1; MDAP[1]"
case_ "MDAP[1] left, RUTG"          --glyph "$X; RUTG[]; PUSHB[] 0; MDAP[1]; PUSHB[] 1; MDAP[1]"
case_ "MIAP[1] cvt=330"             --cvt 330 --glyph "$X; PUSHB[] 0 0; MIAP[1]; PUSHB[] 1 0; MIAP[1]"
case_ "MIAP[0] cvt=330"             --cvt 330 --glyph "$X; PUSHB[] 0 0; MIAP[0]; PUSHB[] 1 0; MIAP[0]"
case_ "MIAP[1] cvt=500 (cut-in)"    --cvt 500 --glyph "$X; PUSHB[] 0 0; MIAP[1]; PUSHB[] 1 0; MIAP[1]"
case_ "MDRP[00100] round"           --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[00100]; PUSHB[] 3; MDRP[00100]"
case_ "MDRP[01100] round+min"       --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01100]; PUSHB[] 3; MDRP[01100]"
case_ "MDRP[01000] min 3px"         --glyph "$X; PUSHB[] 192; SMD[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]"
case_ "MDRP[01100] min 3px"         --glyph "$X; PUSHB[] 192; SMD[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01100]; PUSHB[] 3; MDRP[01100]"
case_ "MIRP[00100] cvt=180"         --cvt 180 --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2 0; MIRP[00100]; PUSHB[] 3 0; MIRP[00100]"
case_ "MIRP[00000] cvt=180"         --cvt 180 --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2 0; MIRP[00000]; PUSHB[] 3 0; MIRP[00000]"
case_ "MIRP[01100] cvt=180"         --cvt 180 --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2 0; MIRP[01100]; PUSHB[] 3 0; MIRP[01100]"
case_ "MIRP[00100] cvt=260"         --cvt 260 --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2 0; MIRP[00100]; PUSHB[] 3 0; MIRP[00100]"
case_ "MDAP[1] p0; MIRP[11101] cvt=180" --cvt 180 --glyph "$X; PUSHB[] 0; MDAP[1]; PUSHB[] 2 0; MIRP[01101]; PUSHB[] 3 0; MIRP[01101]"
case_ "MSIRP 128"                   --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2 128; MSIRP[0]; PUSHB[] 3 128; MSIRP[0]"
case_ "SHPIX +40"                   --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "SCFS 300"                    --glyph "$X; PUSHW[] 0 300; SCFS[]; PUSHW[] 1 300; SCFS[]"
case_ "DELTAP1 +1 all ppem"         --glyph "$X; PUSHB[] 0; SDS[]; PUSHB[] 255 0 1; DELTAP1[]"
case_ "IUP after SHPIX left"        --glyph "$X; PUSHB[] 0 1 2; SLOOP[]; PUSHB[] 40; SHPIX[]; IUP[1]"
case_ "y: MDAP[1] top"              --glyph "SVTCA[0]; PUSHB[] 1; MDAP[1]; PUSHB[] 2; MDAP[1]"
case_ "y: MIRP[01101] height cvt"   --cvt 1300 --glyph "SVTCA[0]; PUSHB[] 0; MDAP[1]; PUSHB[] 1 0; MIRP[01101]; PUSHB[] 2 0; MIRP[01101]"
case_ "y: DELTAP1 top +1"           --glyph "SVTCA[0]; PUSHB[] 0; SDS[]; PUSHB[] 255 1 255 2 2; DELTAP1[]"
echo "TOTAL $good/$total"
