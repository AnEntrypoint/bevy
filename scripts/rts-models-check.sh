#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
oscraft=${OSCRAFT_DIR:-/workspace/oscraft}
pack=${OSCRAFT_PACK_REV:-d8e0e3a09c54f413cf8bfe56c44aee17b053e3cb}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
models=target/rts-src/models
rm -rf target/rts-src && mkdir -p "$models" "$out"
exec > >(tee "$out/models-check.out") 2>&1
echo TREE $(git rev-parse --short HEAD)
git -C "$oscraft" archive "$pack" scenarios/duel-routes/assets/models/character-archer.glb scenarios/duel-routes/assets/models/arc-warden-skinned.glb scenarios/duel-routes/assets/models/tender-skinned.glb scenarios/duel-routes/assets/models/pillar-obelisk.glb scenarios/duel-routes/assets/models/Textures | tar -x -C "$models" --strip-components=4
echo DECODE_INPUT $(ls "$models" | tr '\n' ' ')
cargo test --bin bevy-jayzee glb::tests::quantized_positions_become_float32 > "$out/glb-test.out" 2>&1
echo GLB_TEST_RC $?
cargo build --bin bevy-jayzee > "$out/native-build.out" 2>&1
echo NATIVE_BUILD_RC $?
target/debug/bevy-jayzee gltf-check "$models" target/rts-src rgba8 > "$out/gltf-check.out" 2>&1
gltf_rc=$?
echo GLTF_CHECK_RC $gltf_rc
loaded=$(grep -o '"bevy_loaded":[0-9]*' "$out/gltf-check.out" | tail -1 | cut -d: -f2)
echo GLTF_BEVY_LOADED ${loaded:-0} of $(ls "$models"/*.glb | wc -l)
for model in character-archer arc-warden-skinned tender-skinned pillar-obelisk; do
  grep -q "\"path\":\"$model.glb\"" "$out/gltf-check.out" && grep "\"path\":\"$model.glb\"" "$out/gltf-check.out" | grep -q '"bevy":{"images"' || echo MODEL_NOT_LOADED $model
done
if [ "$gltf_rc" = 0 ] && [ "${loaded:-0}" = 4 ]; then echo MODELS_CHECK_RC 0; else echo MODELS_CHECK_RC 1; fi
