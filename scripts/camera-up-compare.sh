#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/camera-up-compare
mkdir -p "$root"
: > "$root/summary.txt"
FAST_POSES_NVIDIA="high,high-anchorup" FAST_POSES_AMD= FAST_OUT="$root" timeout 900 bash scripts/planet-capture-fast.sh camup > "$root/run.txt" 2>&1
echo "CAPTURE rc=$?" >> "$root/summary.txt"
for pose in high high-anchorup; do
  shot="$root/shot-camup-nvidia-$pose.png"
  if [ -f "$shot" ]; then
    echo "MASKED $pose $(python3 scripts/planet-masked-score.py "$shot" /workspace/tmp/bevy/next/planet-match/spoint-m13-nvidia-high.png scripts/planet-masks-spoint-high.json "$root/masked-$pose.json" "$root/overlay-$pose.png" 2>&1 | tail -1)" >> "$root/summary.txt"
  else
    echo "MASKED $pose MISSING" >> "$root/summary.txt"
  fi
done
echo CAMUP_DONE >> "$root/summary.txt"
