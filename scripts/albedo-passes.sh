#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/albedo-passes
mkdir -p "$root"
for pass in real white; do
  q=""
  [ "$pass" = white ] && q="&albedo=white"
  FAST_QUERY="$q" bash scripts/capture-high-nvidia.sh
  cp /workspace/tmp/bevy/next/capture-high-nvidia/shot-high-nv-nvidia-high.png "$root/$pass.png" 2>/dev/null
  cp /workspace/tmp/bevy/next/capture-high-nvidia/capture-rc.txt "$root/$pass-rc.txt" 2>/dev/null
done
exit 0
