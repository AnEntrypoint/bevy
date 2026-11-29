#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-capture-lane.sh <lane>}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference
tree=$(git rev-parse --short HEAD)
if [ "$(cat "$out/wasm-ready" 2>/dev/null)" != "$tree" ]; then
  echo CAPTURE_REFUSED wasm is not built on $tree
  exit 3
fi
case "$lane" in
  4.5) port=8092 ;;
  12.5) port=8093 ;;
  20.5) port=8094 ;;
  *) echo CAPTURE_REFUSED unknown lane $lane; exit 2 ;;
esac
echo LANE_START $lane $(date +%H:%M:%S)
PORT=$port python3 scripts/serve-wasm.py > "$out/serve-$lane.out" 2>&1 &
serve=$!
for _ in $(seq 1 30); do curl -sf -o /dev/null http://127.0.0.1:$port/web/wasm-rts/index.html && break; sleep 1; done
RTS_BASE=http://127.0.0.1:$port/web/wasm-rts/index.html node scripts/rts-capture.cjs "$out" "$lane" > "$out/capture-$lane.out" 2>&1
echo CAPTURE_RC $?
kill $serve 2>/dev/null
node /workspace/oscraft/scripts/reference/compare-frames.mjs "$ref/frames-lane-$lane" "$out/lane-$lane" 0.5 > "$out/compare-$lane.out" 2>&1
echo COMPARE_LANE_$lane rc $? $(tail -1 "$out/compare-$lane.out" | cut -c1-120)
echo LANE_END $lane $(date +%H:%M:%S)
echo RTS_LANE_DONE $lane
