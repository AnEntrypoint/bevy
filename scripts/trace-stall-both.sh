#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
bash scripts/trace-stall.sh nvidia /usr/share/vulkan/icd.d/nvidia_icd.json
bash scripts/trace-stall.sh amd /usr/share/vulkan/icd.d/radeon_icd.json
echo BOTH_DONE
