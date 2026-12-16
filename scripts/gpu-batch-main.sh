#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
stop_run() { [ -n "${wpid:-}" ] && kill -- -"$wpid" 2>/dev/null; true; }
out=${BATCH_OUT:-/workspace/tmp/bevy/next/batch-main}
mkdir -p "$out"
: > "$out/summary.txt"
wesl=assets/shaders/planet/terrain_material.wesl
cp "$wesl" "$out/wesl.orig"
restore() { cp "$out/wesl.orig" "$wesl"; }
trap restore EXIT
clean() { stop_run; sleep 2; }

echo PHASE nvidia-hidden-30 >> "$out/summary.txt"
clean
for n in $(seq 1 30); do
  WITNESS_HIDE=1 EXPECT_GPU=nvidia VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.json RELAY_PORT=$((9200 + n)) setsid timeout 400 node scripts/live-buy-witness.cjs > "$out/nv-hidden-$n.txt" 2>&1 & wpid=$!
  wait "$wpid"
  rc=$?
  if [ "$rc" = 124 ]; then v=STALL; elif grep -q LIVE_BUY_PASS "$out/nv-hidden-$n.txt"; then v=PASS; else v=FAIL; fi
  echo "nv-hidden $n $v rc=$rc" >> "$out/summary.txt"
  clean
done

capture_both() {
  local tag=$1
  for gpu in nvidia amd; do
    local icd=/usr/share/vulkan/icd.d/nvidia_icd.json gate=/data/workspace/tmp/gate-nv-bevy port=9300
    [ "$gpu" = amd ] && icd=/usr/share/vulkan/icd.d/radeon_icd.json && gate=/data/workspace/tmp/gate-amd-bevy && port=9310
    bash scripts/planet-capture-set.sh "$tag" "$gpu" "$icd" "$gate" "$port" >> "$out/summary.txt" 2>&1
    if [ ! -f /workspace/tmp/bevy/next/planet-match/shot-$tag-$gpu-low.png ]; then
      bash scripts/planet-capture-set.sh "$tag" "$gpu" "$icd" "$gate" $((port + 5)) >> "$out/summary.txt" 2>&1
    fi
  done
}

echo PHASE ablate-baseline >> "$out/summary.txt"
restore
bash scripts/build-wasm.sh > "$out/build-base.txt" 2>&1 || echo BUILD_BASE_FAILED >> "$out/summary.txt"
capture_both base

echo PHASE ablate-add0 >> "$out/summary.txt"
sed -i 's/const AMBIENT_FLOOR_ADD_LEGACY: vec3<f32> = vec3<f32>(0.020, 0.026, 0.038);/const AMBIENT_FLOOR_ADD_LEGACY: vec3<f32> = vec3<f32>(0.0, 0.0, 0.0);/' "$wesl"
bash scripts/build-wasm.sh > "$out/build-add0.txt" 2>&1 || echo BUILD_ADD0_FAILED >> "$out/summary.txt"
capture_both add0
restore
echo BATCH_DONE >> "$out/summary.txt"
