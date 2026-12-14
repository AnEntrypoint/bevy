#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${SPOINT_OUT:-/workspace/tmp/bevy/next/spoint}
mkdir -p "$out"
icd=${GPU_CHROME_ICD:-/usr/share/vulkan/icd.d/nvidia_icd.json}
sport=${SPOINT_PORT:-8330}
spoint=${SPOINT_DIR:-/workspace/spoint}
gate_dir=${SPOINT_GATE_DIR:-/data/workspace/bevy}
pw=/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project
export DISPLAY=${DISPLAY:-:1.0}
export XAUTHORITY=${XAUTHORITY:-/data/cache/srt-desktop/instances/desk1/xauth}
(cd "$spoint" && exec env SPOINT_HOST=127.0.0.1 PORT=$sport timeout 1200 node server.js > "$out/spoint-server.log" 2>&1) &
spid=$!
trap 'kill $spid 2>/dev/null' EXIT
for _ in $(seq 1 90); do curl -sf -o /dev/null http://127.0.0.1:$sport/ && break; sleep 1; done
curl -s -o /dev/null -w "SPOINT_ROOT %{http_code}\n" http://127.0.0.1:$sport/
PLAYWRITER_PROJECT_DIR="$gate_dir" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=${PLAYWRITER_BROWSER_PATH:-/data/cache/bin/chromium} "$pw" start > "$out/gate.out" 2>&1 || { echo GATE_START_FAILED; exit 3; }
dbg=$(PLAYWRITER_PROJECT_DIR="$gate_dir" "$pw" status --json | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const j=JSON.parse(s);process.stdout.write(String(j.debugPort||""))})')
if [ -z "$dbg" ]; then echo NO_GATE_PORT; exit 4; fi
echo GATE_PORT $dbg
timeout 900 node scripts/capture-spoint-reference.cjs "http://127.0.0.1:$sport/?${SPOINT_QUERY:-app=tps-game}" "$dbg" "$out" "${SPOINT_NAME:-gpu}"
rc=$?
echo SPOINT_CAPTURE_RC $rc
exit $rc
