#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${ABLATE_OUT:-/workspace/tmp/bevy/next/ablate-add}
mkdir -p "$out"
: > "$out/summary.txt"
cp assets/shaders/planet/terrain_material.wesl "$out/wesl.orig"
sed -i 's/const AMBIENT_FLOOR_ADD_LEGACY: vec3<f32> = vec3<f32>(0.020, 0.026, 0.038);/const AMBIENT_FLOOR_ADD_LEGACY: vec3<f32> = vec3<f32>(0.0, 0.0, 0.0);/' assets/shaders/planet/terrain_material.wesl
grep -q "AMBIENT_FLOOR_ADD_LEGACY: vec3<f32> = vec3<f32>(0.0, 0.0, 0.0)" assets/shaders/planet/terrain_material.wesl || { echo ABLATE_EDIT_FAILED >> "$out/summary.txt"; cp "$out/wesl.orig" assets/shaders/planet/terrain_material.wesl; exit 3; }
WASM_PROFILE=release bash scripts/build-wasm.sh > "$out/build.txt" 2>&1 || { echo BUILD_FAILED >> "$out/summary.txt"; cp "$out/wesl.orig" assets/shaders/planet/terrain_material.wesl; exit 4; }
bash scripts/planet-capture-set.sh add0 nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy 9950 >> "$out/summary.txt" 2>&1
bash scripts/planet-capture-set.sh add0 amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy 9960 >> "$out/summary.txt" 2>&1
cp "$out/wesl.orig" assets/shaders/planet/terrain_material.wesl
echo ABLATE_DONE >> "$out/summary.txt"
