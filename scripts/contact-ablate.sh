#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${CONTACT_OUT:-/workspace/tmp/bevy/next/contact-ablate}
refs=/workspace/tmp/bevy/next/planet-match
mkdir -p "$out"
: > "$out/summary.txt"
wesl=assets/shaders/planet/terrain_material.wesl
cp "$wesl" "$out/wesl.on"
cp "$wesl" "$out/wesl.off"
sed -i '/^fn contact_occlusion/a\    return 1.0;' "$out/wesl.off"
restore() { cp "$out/wesl.on" "$wesl"; }
trap restore EXIT
capture_both() {
  PLANET_CAPTURE_OUT="$out" bash scripts/planet-capture-set.sh "$1" nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy 9400 >> "$out/summary.txt" 2>&1
  PLANET_CAPTURE_OUT="$out" bash scripts/planet-capture-set.sh "$1" amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy 9410 >> "$out/summary.txt" 2>&1
}
echo PHASE off >> "$out/summary.txt"
cp "$out/wesl.off" "$wesl"
bash scripts/build-wasm.sh > "$out/build-off.txt" 2>&1 || echo BUILD_OFF_FAILED >> "$out/summary.txt"
capture_both coff
echo PHASE on >> "$out/summary.txt"
restore
bash scripts/build-wasm.sh > "$out/build-on.txt" 2>&1 || echo BUILD_ON_FAILED >> "$out/summary.txt"
capture_both con
restore
for tag in coff con; do for gpu in nvidia amd; do for pose in high low shoreline; do
  shot="$out/shot-$tag-$gpu-$pose.png"
  if [ -f "$shot" ]; then
    echo "REGION $tag $gpu $pose $(python3 scripts/planet-regions.py "$shot" "$refs/spoint-m13-$gpu-$pose.png" "$out/regions-$tag-$gpu-$pose.json" 2>&1 | tail -1)" >> "$out/summary.txt"
  else
    echo "REGION $tag $gpu $pose MISSING" >> "$out/summary.txt"
  fi
done; done; done
echo CONTACT_DONE >> "$out/summary.txt"
