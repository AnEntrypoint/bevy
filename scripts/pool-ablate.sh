#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${POOL_OUT:-/workspace/tmp/bevy/next/pool-ablate}
mkdir -p "$out"
: > "$out/summary.txt"
wesl=assets/shaders/planet/terrain_material.wesl
cp "$wesl" "$out/wesl.pool"
git show origin/main:"$wesl" > "$out/wesl.base"
restore() { cp "$out/wesl.pool" "$wesl"; }
trap restore EXIT
capture_both() {
  bash scripts/planet-capture-set.sh "$1" nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy 9400 >> "$out/summary.txt" 2>&1
  bash scripts/planet-capture-set.sh "$1" amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy 9410 >> "$out/summary.txt" 2>&1
}
echo PHASE base >> "$out/summary.txt"
cp "$out/wesl.base" "$wesl"
bash scripts/build-wasm.sh > "$out/build-base.txt" 2>&1 || echo BUILD_BASE_FAILED >> "$out/summary.txt"
capture_both pbase
echo PHASE pool >> "$out/summary.txt"
restore
bash scripts/build-wasm.sh > "$out/build-pool.txt" 2>&1 || echo BUILD_POOL_FAILED >> "$out/summary.txt"
capture_both ppool
restore
echo POOL_DONE >> "$out/summary.txt"
