#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${1:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
band=${2:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
ticks=${3:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
PW=${PW:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
export PLAYWRITER_IDLE_MS=${PLAYWRITER_IDLE_MS:-900000} PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium
mkdir -p "$out"
start_browser() {
  $PW stop > /dev/null 2>&1
  $PW start > "$out.pw-start.log" 2>&1 || return 1
  $PW status --json 2>/dev/null | sed -n '/^{/,$p' | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>console.log(JSON.parse(s).debugPort))'
}
port=$(start_browser) || { echo BAND_REFUSED playwriter start; exit 3; }
timeout "${HEARTBEAT_LIMIT_S:-1800}" bash -c 'while sleep 20; do "$1" status > /dev/null 2>&1; done' heartbeat "$PW" &
hb=$!
trap 'kill $hb 2>/dev/null' EXIT
failed=0
IFS=',' read -ra list <<< "$ticks"
for tick in "${list[@]}"; do
  name=$(printf 'tick-%04d' "$tick")
  if [ -s "$out/$name.png" ] && [ -s "$out/$name.json" ]; then continue; fi
  ok=0
  for attempt in 1 2 3; do
    CDP_URL=http://127.0.0.1:$port RTS_TICKS=$tick node scripts/rts-capture-band.cjs "$out" "$band" "$tick" && { ok=1; break; }
    echo BAND_RETRY tick $tick attempt $attempt
    port=$(start_browser) || break
  done
  [ "$ok" = 1 ] || { failed=1; break; }
done
[ "$failed" = 0 ] && rc=0 || rc=5
echo BAND_RC $rc
exit $rc
