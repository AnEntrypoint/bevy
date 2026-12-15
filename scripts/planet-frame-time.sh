#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${FT_OUT:-/workspace/tmp/bevy/next/frametime}
mkdir -p "$out"
port=${FT_PORT:-8095}
name=${FT_NAME:-gpu}
PORT=$port python3 scripts/serve-wasm.py > "$out/serve-$name.out" 2>&1 &
serve=$!
trap 'kill $serve 2>/dev/null; wait 2>/dev/null' EXIT
for _ in $(seq 1 30); do curl -sf -o /dev/null http://127.0.0.1:$port/web/wasm/index.html && break; sleep 1; done
dbg=${FT_DBG:-}
if [ -z "$dbg" ]; then
  endpoint=$(bash scripts/platform-browser.sh) || { echo PLATFORM_BROWSER_FAILED; exit 3; }
  dbg=${endpoint##*:}
fi
echo DBG_PORT $dbg
timeout 900 node scripts/planet-frame-time.cjs "http://127.0.0.1:$port/web/wasm/index.html?${FT_QUERY:-pose=flight&still=1}" "$dbg" "$out" "$name"
rc=$?
echo FRAME_TIME_RC $rc
exit $rc
