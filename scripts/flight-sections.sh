#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/flight-sections
mkdir -p "$out"
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_OUT="$out" timeout 900 bash scripts/peak-mem.sh bash scripts/planet-capture-fast.sh flsec > "$out/peak.txt" 2>&1
echo "FLSEC_RC $?" > "$out/summary.txt"
grep -h "^SECTIONS" "$out"/batch-flsec-nvidia.txt > "$out/sections.log" 2>/dev/null
