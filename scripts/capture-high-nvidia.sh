#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/capture-high-nvidia
mkdir -p "$out"
start=$(date +%s)
FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_OUT="$out" timeout 900 bash scripts/peak-mem.sh bash scripts/planet-capture-fast.sh high-nv > "$out/peak.txt" 2>&1
echo "CAPTURE_RC $? $(tail -1 "$out/peak.txt") SECONDS $(( $(date +%s) - start ))" > "$out/summary.txt"
grep -h "UNSETTLED" "$out"/batch-high-nv-nvidia.txt > "$out/unsettled.log" 2>/dev/null
grep -h "^PHASE" "$out"/batch-high-nv-nvidia.txt >> "$out/summary.txt" 2>/dev/null
