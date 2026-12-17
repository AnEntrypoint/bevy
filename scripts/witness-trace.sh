#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/witness-trace
mkdir -p "$root/insp1" "$root/insp0"
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_OUT="$root/insp1" FLIGHT_SECONDS=60 TRACE_PORT=10030 node scripts/trace-browser.cjs --seconds=170 --out="$root/insp1/trace" > "$root/insp1/tracer.txt" 2>&1 &
tpid=$!
timeout 1500 bash scripts/planet-capture-fast.sh trace1 > "$root/run1.txt" 2>&1
echo "TRACE1_RC $?" > "$root/summary.txt"
wait "$tpid"
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=0&atlas=1' FAST_OUT="$root/insp0" FLIGHT_SECONDS=60 TRACE_PORT=10030 node scripts/trace-browser.cjs --seconds=170 --out="$root/insp0/trace" > "$root/insp0/tracer.txt" 2>&1 &
tpid=$!
timeout 1500 bash scripts/planet-capture-fast.sh trace0 > "$root/run0.txt" 2>&1
echo "TRACE0_RC $?" >> "$root/summary.txt"
wait "$tpid"
for d in insp1 insp0; do
  grep -h "^TRACE-NODE\|^GATE_RUN\|^INSTANCED-WINDOW\|^ATLAS-CULL-WINDOW\|^GC-WINDOW\|^VEG-WINDOW" "$root/$d"/batch-*.txt "$root/$d/tracer.txt" > "$root/$d.log" 2>/dev/null || true
done
exit 0
