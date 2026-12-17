#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/witness-trace
mkdir -p "$root"
export TRACE_OUT=1
export EXEC_TIMEOUT_MS=240000
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_OUT="$root/insp1" FLIGHT_SECONDS=60 timeout 1500 bash scripts/planet-capture-fast.sh trace1 > "$root/run1.txt" 2>&1
echo "TRACE1_RC $?" > "$root/summary.txt"
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=0&atlas=1' FAST_OUT="$root/insp0" FLIGHT_SECONDS=60 timeout 1500 bash scripts/planet-capture-fast.sh trace0 > "$root/run0.txt" 2>&1
echo "TRACE0_RC $?" >> "$root/summary.txt"
for d in insp1 insp0; do
  grep -h "^TRACE-SUMMARY\|^GATE_RUN\|^INSTANCED-WINDOW\|^ATLAS-CULL-WINDOW\|^GC-WINDOW\|^VEG-WINDOW" "$root/$d"/batch-*.txt > "$root/$d.log" 2>/dev/null || true
done
exit 0
