#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${1:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
band=${2:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
ticks=${3:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
PW=${PW:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
export PLAYWRITER_IDLE_MS=${PLAYWRITER_IDLE_MS:-900000} PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium
$PW start > "$out.pw-start.log" 2>&1 || { echo BAND_REFUSED playwriter start; exit 3; }
( while sleep 20; do $PW status > /dev/null 2>&1; done ) &
hb=$!
port=$($PW status --json 2>/dev/null | sed -n '/^{/,$p' | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>console.log(JSON.parse(s).debugPort))')
CDP_URL=http://127.0.0.1:$port node scripts/rts-capture-band.cjs "$out" "$band" "$ticks"
rc=$?
kill $hb 2>/dev/null
echo BAND_RC $rc
exit $rc
