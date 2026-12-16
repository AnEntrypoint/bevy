#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/idle-sections
mkdir -p "$out"
FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_OUT="$out" timeout 900 bash scripts/planet-capture-fast.sh idlesec > "$out/run.txt" 2>&1
echo "IDLESEC_RC $?" > "$out/summary.txt"
grep -h "^SECTIONS" "$out"/batch-idlesec-nvidia.txt > "$out/sections.log" 2>/dev/null || true
exit 0
