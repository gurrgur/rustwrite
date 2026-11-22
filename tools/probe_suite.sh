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
FILTER=${1:-${FILTER:-}}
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
case_ "post-IUP SHPIX x"            --glyph "$X; IUP[1]; IUP[0]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "post-IUPx only SHPIX x"       --glyph "$X; IUP[1]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "post-IUP MDRP min 3px"        --glyph "$X; IUP[1]; IUP[0]; PUSHB[] 192; SMD[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]"
case_ "post-IUP MIAP[0] cvt=330"     --cvt 330 --glyph "$X; IUP[1]; IUP[0]; PUSHB[] 0 0; MIAP[0]; PUSHB[] 1 0; MIAP[0]"
case_ "diag pv (SPVFS 1,1) fv x: MDRP min 3px" --glyph "$X; PUSHW[] 16384 16384; SPVFS[]; PUSHB[] 192; SMD[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]"
case_ "diag pv fv x: MDRP round"     --glyph "$X; PUSHW[] 16384 8000; SPVFS[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[00100]; PUSHB[] 3; MDRP[00100]"
case_ "diag pv fv x: MIRP cvt=300"   --cvt 300 --glyph "$X; PUSHW[] 16384 8000; SPVFS[]; PUSHB[] 0; SRP0[]; PUSHB[] 2 0; MIRP[00100]; PUSHB[] 3 0; MIRP[00100]"
case_ "pv x fv diag: MDRP min 3px"   --glyph "$X; PUSHW[] 16384 8000; SFVFS[]; PUSHB[] 192; SMD[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]"
case_ "pv y fv x: MDRP min (no effect?)" --glyph "SVTCA[1]; SPVTCA[0]; PUSHB[] 192; SMD[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]"
case_ "touched (MDAP[0]) then SHPIX +40"  --glyph "$X; PUSHB[] 2; MDAP[0]; PUSHB[] 3; MDAP[0]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "touched by MDRP then SHPIX +40"     --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[00000]; PUSHB[] 3; MDRP[00000]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "SHPIX in function"                  --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]; ENDF[]" --glyph "$X; PUSHB[] 0; CALL[]"
case_ "SHPIX single point p2 (+64)"         --glyph "$X; PUSHB[] 2 64; SHPIX[]"
case_ "SHPIX inside IF (always true)"      --glyph "$X; PUSHB[] 1; IF[]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]; EIF[]"
case_ "SHPIX inside IF MPPEM>=1"           --glyph "$X; MPPEM[]; PUSHB[] 1; GTEQ[]; IF[]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]; EIF[]"
case_ "SHPIX 2 pts after MIRP touch"       --cvt 200 --glyph "$X; PUSHB[] 0; SRP0[]; PUSHB[] 2 0; MIRP[00000]; PUSHB[] 3 0; MIRP[00000]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "fn: IF(1) SHPIX"                    --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 40 0; CALL[]"
case_ "fn: MPPEM IF SHPIX (Verdana fn 55)"  --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 40 1 99 0; CALL[]"
case_ "fn: SHPIX single pt"                 --fpgm "PUSHB[] 0; FDEF[]; SHPIX[]; ENDF[]" --glyph "$X; PUSHB[] 2 40 0; CALL[]"
case_ "fn: MPPEM POP; SHPIX"               --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; POP[]; SHPIX[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "glyph: MPPEM POP; fn: SHPIX"         --fpgm "PUSHB[] 0; FDEF[]; SHPIX[]; ENDF[]" --glyph "$X; MPPEM[]; POP[]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fn: MPPEM POP; ENDF; then SHPIX in glyph" --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; POP[]; ENDF[]" --glyph "$X; PUSHB[] 0; CALL[]; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "fn: 2pts SHPIX after IF(1)"          --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fn: MPPEM POP; MDRP min3"            --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; POP[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]; ENDF[]" --glyph "$X; PUSHB[] 192; SMD[]; PUSHB[] 0; CALL[]"
case_ "fn: MPPEM POP; IF(1) SHPIX"          --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; POP[]; PUSHB[] 1; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fn: MPPEM GT IF SHPIX (2pts)"         --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; MPPEM[]; LT[]; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "glyph: MPPEM LT IF SHPIX (2pts)"      --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 1; MPPEM[]; LT[]; IF[]; SHPIX[]; EIF[]"
case_ "fn: MPPEM LT IF MDRP min3"            --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; MPPEM[]; LT[]; IF[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 192; SMD[]; PUSHB[] 0; CALL[]"
case_ "fn: MPPEM LT IF MIAP cvt330"          --cvt 330 --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; MPPEM[]; LT[]; IF[]; PUSHB[] 0 0; MIAP[0]; PUSHB[] 1 0; MIAP[0]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 0; CALL[]"
case_ "fn: MPPEM LT IF y SHPIX"              --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; MPPEM[]; LT[]; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "SVTCA[0]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fn55: 2 points"                      --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 1 99 0; CALL[]"
case_ "fn55: no ELSE, 1pt"                  --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 40 1 99 0; CALL[]"
case_ "fn55: single compare, 1pt"           --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 40 99 0; CALL[]"
case_ "glyph fn55 inline 1pt"               --glyph "$X; PUSHB[] 2 40 1 99; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]"
case_ "fn: MPPEM LT IF SHPIX 1pt"           --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; MPPEM[]; LT[]; IF[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 40 0; CALL[]"
case_ "fnelse: IF(1) SHPIX ELSE POP POP"    --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fnelse: IF(1) SHPIX ELSE (empty)"    --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; IF[]; SHPIX[]; ELSE[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fnelse: IF(1) MDRP min3 ELSE"        --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; IF[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]; ELSE[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 192; SMD[]; PUSHB[] 0; CALL[]"
case_ "fnelse: IF(0) POP ELSE SHPIX"        --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 0; IF[]; POP[]; ELSE[]; SHPIX[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "fnelse: y IF(1) SHPIX ELSE"          --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 1; IF[]; SHPIX[]; ELSE[]; EIF[]; ENDF[]" --glyph "SVTCA[0]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "sig: ELSE..EIF; MPPEM POP; SHPIX"      --fpgm "PUSHB[] 0; FDEF[]; PUSHB[] 0; IF[]; ELSE[]; EIF[]; MPPEM[]; POP[]; SHPIX[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "sig: MPPEM POP; IF(1) SHPIX ELSE EIF"   --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; POP[]; PUSHB[] 1; IF[]; SHPIX[]; ELSE[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 0; CALL[]"
case_ "sig: MPPEM GTEQ IF SHPIX ELSE POP POP"  --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 99 0; CALL[]"
case_ "sig: fn55 but MDRP instead of SHPIX"     --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; PUSHB[] 0; SRP0[]; PUSHB[] 2; MDRP[01000]; PUSHB[] 3; MDRP[01000]; ELSE[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 192; SMD[]; PUSHB[] 1 99 0; CALL[]"
case_ "sig: fn55 called, y direction"          --fpgm "PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]" --glyph "SVTCA[0]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40 1 99 0; CALL[]"
FN55="PUSHB[] 0; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]"
case_ "fn55sig: native mode x"   --prep "PUSHB[] 4 3; INSTCTRL[]" --fpgm "$FN55" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 1 99 0; CALL[]"
case_ "fn55sig: native mode y"   --prep "PUSHB[] 4 3; INSTCTRL[]" --fpgm "$FN55" --glyph "SVTCA[0]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40 1 99 0; CALL[]"
case_ "fn55sig: compat, after IUP y" --fpgm "$FN55" --glyph "SVTCA[0]; IUP[0]; IUP[1]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40 1 99 0; CALL[]"
case_ "fn55sig: fn number 7"    --fpgm "PUSHB[] 7; FDEF[]; MPPEM[]; GTEQ[]; SWAP[]; MPPEM[]; LTEQ[]; AND[]; IF[]; SHPIX[]; ELSE[]; POP[]; POP[]; EIF[]; ENDF[]" --glyph "$X; PUSHB[] 2 3 2; SLOOP[]; PUSHB[] 40 1 99 7; CALL[]"
case_ "postiup-y: SHPIX top +40"         --glyph "SVTCA[0]; IUP[0]; IUP[1]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "postiup-y: MDAP[1] top"            --glyph "SVTCA[0]; IUP[0]; IUP[1]; PUSHB[] 1; MDAP[1]; PUSHB[] 2; MDAP[1]"
case_ "postiup-y: MIRP height cvt"        --cvt 1300 --glyph "SVTCA[0]; IUP[0]; IUP[1]; PUSHB[] 0; MDAP[1]; PUSHB[] 1 0; MIRP[01101]; PUSHB[] 2 0; MIRP[01101]"
case_ "postiup-y: DELTAP1 top"            --glyph "SVTCA[0]; IUP[0]; IUP[1]; PUSHB[] 0; SDS[]; PUSHB[] 255 1 255 2 2; DELTAP1[]"
case_ "postiupY-only: SHPIX top"          --glyph "SVTCA[0]; IUP[0]; PUSHB[] 1 2 2; SLOOP[]; PUSHB[] 40; SHPIX[]"
case_ "ydelta: touched top then DELTAP1"   --glyph "SVTCA[0]; PUSHB[] 1; MDAP[0]; PUSHB[] 2; MDAP[0]; PUSHB[] 0; SDS[]; PUSHB[] 255 1 255 2 2; DELTAP1[]"
case_ "ydelta: untouched DELTAP1 (ppem 24)" --glyph "SVTCA[0]; PUSHB[] 0; SDS[]; PUSHB[] 255 1 255 2 2; DELTAP1[]"
echo "TOTAL $good/$total"
