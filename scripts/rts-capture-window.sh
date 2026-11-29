#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference
models=target/rts-src/models
rm -rf target/rts-src && mkdir -p "$models" "$out"
git -C /workspace/oscraft archive origin/main scenarios/duel-routes/assets/models/character-archer.glb scenarios/duel-routes/assets/models/arc-warden-skinned.glb scenarios/duel-routes/assets/models/tender-skinned.glb scenarios/duel-routes/assets/models/pillar-obelisk.glb scenarios/duel-routes/assets/models/Textures | tar -x -C "$models" --strip-components=4
echo DECODE_INPUT $(ls "$models" | tr '\n' ' ')
target/release/bevy-jayzee gltf-check "$models" target/rts-src rgba8 > "$out/gltf-check.out" 2>&1
echo GLTF_CHECK_RC $?
WASM_PROFILE=dev bash scripts/build-wasm.sh > "$out/wasm-build.out" 2>&1
echo WASM_BUILD_RC $?
mkdir -p web/wasm/assets/rts/models && cp -r target/gltf-cache-rgba8/. web/wasm/assets/rts/models/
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
