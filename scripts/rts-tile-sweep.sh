#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
tiles=${TILES:-4 5 6 10}
mkdir -p "$out"
echo TREE $(git rev-parse --short HEAD)
RTS_OUT="$out" RTS_PROFILE=release bash scripts/rts-wasm-cargo.sh > "$out/sweep-cargo.out" 2>&1
rc=$?
echo SWEEP_CARGO_RC $rc
[ "$rc" = 0 ] || { echo SWEEP_REFUSED cargo; echo TILE_SWEEP_DONE; exit 3; }
rm -f "$out/wasm-ready"
RTS_BINDGEN_LIMIT_KB=2500000 RTS_OUT="$out" RTS_PROFILE=release bash scripts/rts-wasm-bindgen.sh > "$out/sweep-bindgen.out" 2>&1
echo SWEEP_BINDGEN_RC $?
[ -s "$out/wasm-ready" ] || { echo SWEEP_REFUSED no wasm-ready; echo TILE_SWEEP_DONE; exit 4; }
echo READY $(cat "$out/wasm-ready")
for v in $tiles; do
  dir="$out/tsweep-$v"; rm -rf "$dir"; mkdir -p "$dir"; cp "$out/wasm-ready" "$dir/"
  RTS_OUT="$dir" RTS_EXTRA="&gtile=$v" bash scripts/rts-capture-lane.sh 4.5 640 640 > "$dir/capture.out" 2>&1
  node scripts/rts-ground-channels.mjs /workspace/tmp/oscraft/reference/frames-lane-4.5 "$dir/lane-4.5" 0640 > "$dir/channels.out" 2>&1
  echo TILE $v $(cat "$dir/channels.out")
  node scripts/rts-ground-crop.mjs /workspace/tmp/oscraft/reference/frames-lane-4.5/tick-0640.png "$dir/lane-4.5/tick-0640.png" "$dir/crop.png" 1100 1000 256 > "$dir/crop.out" 2>&1
done
echo TILE_SWEEP_DONE
