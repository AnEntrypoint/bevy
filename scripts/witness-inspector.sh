#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/witness-inspector
mkdir -p "$out"
FAST_POSES_NVIDIA=flight,high FAST_POSES_AMD=flight,high FAST_QUERY='&inspector=1' FAST_OUT="$out" FLIGHT_SECONDS=60 timeout 2400 bash scripts/planet-capture-fast.sh witness > "$out/run.txt" 2>&1
echo "WITNESS_RC $?" > "$out/summary.txt"
grep -h "^PLANET\|^RENDER\|^SECTIONS\|^IDLE-WINDOW\|^INSPECTOR" "$out"/batch-witness-*.txt > "$out/witness.log" 2>/dev/null || true
exit 0
