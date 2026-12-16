#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/capture-high-nvidia
mkdir -p "$out"
start=$(date +%s)
FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_OUT="$out" timeout 900 bash scripts/peak-mem.sh bash scripts/planet-capture-fast.sh high-nv > "$out/peak.txt" 2>&1
rc=$?
echo "CAPTURE_RC $rc SECONDS $(( $(date +%s) - start ))" > "$out/capture-rc.txt"
grep -h "UNSETTLED" "$out"/batch-high-nv-nvidia.txt > "$out/unsettled.log" 2>/dev/null
grep -h "^PHASE" "$out"/batch-high-nv-nvidia.txt > "$out/phases.txt" 2>/dev/null
