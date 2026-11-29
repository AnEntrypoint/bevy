#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference
tree=$(git rev-parse --short HEAD)
if ! grep -qx "TREE $tree" "$out/models-check.out" 2>/dev/null || ! grep -qx "MODELS_CHECK_RC 0" "$out/models-check.out" 2>/dev/null; then
  echo CAPTURE_REFUSED models-check is not green on $tree
  exit 3
fi
WASM_PROFILE=dev bash scripts/build-wasm.sh > "$out/wasm-build.out" 2>&1 &
build=$!
peak=0
while kill -0 "$build" 2>/dev/null; do
  for pid in $(pgrep -x wasm-bindgen 2>/dev/null); do
    rss=$(awk '/VmRSS/ {print $2}' "/proc/$pid/status" 2>/dev/null)
    [ "${rss:-0}" -gt "$peak" ] && peak=$rss
  done
  sleep 0.2
done
wait "$build"
echo WASM_BUILD_RC $?
echo BINDGEN_PEAK_KB $peak
mkdir -p web/wasm/assets/rts/models
for model in character-archer arc-warden-skinned tender-skinned pillar-obelisk; do
  cp "target/gltf-cache-rgba8/$model.glb" web/wasm/assets/rts/models/
done
PORT=8092 python3 scripts/serve-wasm.py > "$out/serve.out" 2>&1 &
serve=$!
for _ in $(seq 1 30); do curl -sf -o /dev/null http://127.0.0.1:8092/web/wasm/index.html && break; sleep 1; done
node scripts/rts-capture.cjs "$out" 4.5,12.5,20.5 > "$out/capture.out" 2>&1
echo CAPTURE_RC $?
kill $serve 2>/dev/null
for lane in 4.5 12.5 20.5; do
  node /workspace/oscraft/scripts/reference/compare-frames.mjs "$ref/frames-lane-$lane" "$out/lane-$lane" 0.5 > "$out/compare-$lane.out" 2>&1
  echo COMPARE_LANE_$lane rc $? $(tail -1 "$out/compare-$lane.out" | cut -c1-120)
done
echo RTS_CAPTURE_DONE
