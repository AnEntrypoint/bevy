#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${NV_WINDOW_OUT:-/workspace/tmp/bevy/next/nvidia-window}
mkdir -p "$out"
: > "$out/summary.txt"
if ! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.json node scripts/gpu-probe.cjs > "$out/probe.txt" 2>&1; then
  echo PROBE_FAILED_FAST >> "$out/summary.txt"; cat "$out/probe.txt" >> "$out/summary.txt"; exit 3
fi
echo PROBE_OK >> "$out/summary.txt"
EXPECT_GPU=nvidia VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.json RELAY_PORT=9900 timeout 400 node scripts/live-buy-witness.cjs > "$out/normal.txt" 2>&1
echo "NORMAL rc=$?" >> "$out/summary.txt"
WITNESS_HIDE=1 EXPECT_GPU=nvidia VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.json RELAY_PORT=9901 timeout 400 node scripts/live-buy-witness.cjs > "$out/hidden.txt" 2>&1
echo "HIDDEN rc=$?" >> "$out/summary.txt"
echo WINDOW_DONE >> "$out/summary.txt"
