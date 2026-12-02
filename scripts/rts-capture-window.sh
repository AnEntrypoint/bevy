#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference
mkdir -p "$out"
tree=$(git rev-parse --short HEAD)
echo TREE $tree
bash scripts/rts-models-check.sh
if ! grep -qx "TREE $tree" "$out/models-check.out" || ! grep -qx 'MODELS_CHECK_RC 0' "$out/models-check.out"; then
  echo CAPTURE_REFUSED models-check is not green on $tree
  echo RTS_CAPTURE_DONE refused
  exit 3
fi
RTS_OUT="$out" RTS_PROFILE=release bash scripts/rts-wasm-cargo.sh > "$out/wasm-cargo.out" 2>&1
echo WASM_CARGO_RC $?
RTS_OUT="$out" RTS_PROFILE=release bash scripts/rts-wasm-bindgen.sh > "$out/bindgen-window.out" 2>&1
echo BINDGEN_WINDOW_RC $?
grep -E 'BINDGEN_PEAK_KB|BINDGEN_UNDER_LIMIT|BINDGEN_RC' "$out/bindgen-window.out"
if [ ! -s "$out/wasm-ready" ]; then
  echo CAPTURE_REFUSED wasm-ready not written: bindgen over the limit or failed
  echo RTS_CAPTURE_DONE refused
  exit 4
fi
for lane in 4.5 12.5 20.5; do
  for from in 0 384 896; do
    to=$((from + 384)); [ "$to" -gt 1280 ] && to=1280
    RTS_OUT="$out" bash scripts/rts-capture-lane.sh "$lane" "$from" "$to" >> "$out/lanes.out" 2>&1
    echo LANE_PART_RC $lane $from $to $?
  done
  node /workspace/oscraft/scripts/reference/compare-frames.mjs "$ref/frames-lane-$lane" "$out/lane-$lane" 0.5 > "$out/compare-$lane.out" 2>&1
  echo COMPARE_LANE_$lane rc $? $(tail -1 "$out/compare-$lane.out" | cut -c1-160)
done
echo RTS_CAPTURE_DONE
