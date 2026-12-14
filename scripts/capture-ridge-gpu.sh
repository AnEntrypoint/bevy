#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RIDGE_OUT:-/workspace/tmp/bevy/next/planet}
mkdir -p "$out"
icd=${GPU_CHROME_ICD:-/usr/share/vulkan/icd.d/nvidia_icd.json}
port=${RIDGE_PORT:-8093}
gate_dir=${RIDGE_GATE_DIR:-/data/workspace/bevy}
pw=/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project
export DISPLAY=${DISPLAY:-:1.0}
export XAUTHORITY=${XAUTHORITY:-/data/cache/srt-desktop/instances/desk1/xauth}
echo ICD $icd
PORT=$port python3 scripts/serve-wasm.py > "$out/serve.out" 2>&1 &
serve=$!
trap 'kill $serve 2>/dev/null; wait 2>/dev/null' EXIT
for _ in $(seq 1 30); do curl -sf -o /dev/null http://127.0.0.1:$port/web/wasm/index.html && break; sleep 1; done
PLAYWRITER_PROJECT_DIR="$gate_dir" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=${PLAYWRITER_BROWSER_PATH:-/data/cache/bin/chromium} "$pw" start > "$out/gate.out" 2>&1 || { echo GATE_START_FAILED; cat "$out/gate.out"; exit 3; }
dbg=$(GATE_DIR="$gate_dir" PLAYWRITER_PROJECT_DIR="$gate_dir" "$pw" status --json | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const j=JSON.parse(s);process.stdout.write(String(j.debugPort||""))})')
if [ -z "$dbg" ]; then echo NO_GATE_PORT; exit 4; fi
echo GATE_PORT $dbg
RIDGE_NAME=${RIDGE_NAME:-gpu} timeout 900 node scripts/capture-ridge-gpu.cjs "http://127.0.0.1:$port/web/wasm/index.html?pose=flight&still=1" "$dbg" "$out"
crc=$?
echo CAPTURE_RC $crc
exit $crc
