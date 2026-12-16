#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/sun-compare
mkdir -p "$root"
: > "$root/summary.txt"
for tod in 0.3 0.5; do
  dir="$root/tod-$tod"
  mkdir -p "$dir"
  FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_QUERY="&tod=$tod" FAST_OUT="$dir" timeout 900 bash scripts/planet-capture-fast.sh "tod$tod" > "$dir/run.txt" 2>&1
  echo "CAPTURE tod=$tod rc=$?" >> "$root/summary.txt"
  shot="$dir/shot-tod$tod-nvidia-high.png"
  if [ -f "$shot" ]; then
    echo "MASKED tod=$tod $(python3 scripts/planet-masked-score.py "$shot" /workspace/tmp/bevy/next/planet-match/spoint-m13-nvidia-high.png scripts/planet-masks-spoint-high.json "$dir/masked.json" 2>&1 | tail -1)" >> "$root/summary.txt"
  else
    echo "MASKED tod=$tod MISSING" >> "$root/summary.txt"
  fi
done
echo SUN_DONE >> "$root/summary.txt"
