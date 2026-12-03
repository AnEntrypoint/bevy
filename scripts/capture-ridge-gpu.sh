#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RIDGE_OUT:-/workspace/tmp/bevy/next/planet11}
mkdir -p "$out"
icd=${GPU_CHROME_ICD:-/etc/vulkan/icd.d/nvidia_icd.json}
port=${RIDGE_PORT:-8093}
dbg=${RIDGE_DBG:-9440}
echo ICD $icd
PORT=$port python3 scripts/serve-wasm.py > "$out/serve.out" 2>&1 &
serve=$!
trap 'kill $serve $chrome 2>/dev/null; wait 2>/dev/null' EXIT
chrome=0
for _ in $(seq 1 30); do curl -sf -o /dev/null http://127.0.0.1:$port/web/wasm/index.html && break; sleep 1; done
DISPLAY=:1 VK_ICD_FILENAMES="$icd" /usr/lib/chromium/chromium.real --no-sandbox --enable-unsafe-swiftshader --use-angle=vulkan --enable-features=Vulkan --remote-debugging-port=$dbg --user-data-dir="$out/profile" about:blank > "$out/chrome.out" 2>&1 &
chrome=$!
for _ in $(seq 1 60); do curl -sf -o /dev/null http://127.0.0.1:$dbg/json/version && break; sleep 1; done
echo CHROME_UP $(curl -s http://127.0.0.1:$dbg/json/version | grep -o '"Browser": *"[^"]*"')
if [ "${PROBE_ONLY:-0}" = 1 ]; then node scripts/capture-ridge-gpu.cjs --probe "http://127.0.0.1:$port/web/wasm/index.html?pose=flight&still=1" "$dbg" "$out"; exit $?; fi
node scripts/capture-ridge-gpu.cjs "http://127.0.0.1:$port/web/wasm/index.html?pose=flight&still=1" "$dbg" "$out"; crc=$?; echo CAPTURE_RC $crc; exit $crc
echo RIDGE_DONE
