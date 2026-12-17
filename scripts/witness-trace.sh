#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/witness-trace
rm -rf "$root"
mkdir -p "$root/insp1" "$root/insp0"
TRACE_PORT=10030 node scripts/trace-browser.cjs --seconds=250 --out="$root/insp1/trace" > "$root/insp1/tracer.txt" 2>&1 &
tpid=$!
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_OUT="$root/insp1" FLIGHT_SECONDS=60 timeout 900 bash scripts/planet-capture-fast.sh trace1 > "$root/run1.txt" 2>&1
echo "TRACE1_RC $?" > "$root/summary.txt"
wait "$tpid"
TRACE_PORT=10030 node scripts/trace-browser.cjs --seconds=250 --out="$root/insp0/trace" > "$root/insp0/tracer.txt" 2>&1 &
tpid=$!
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=0&atlas=1' FAST_OUT="$root/insp0" FLIGHT_SECONDS=60 timeout 900 bash scripts/planet-capture-fast.sh trace0 > "$root/run0.txt" 2>&1
echo "TRACE0_RC $?" >> "$root/summary.txt"
wait "$tpid"
for d in insp1 insp0; do
  if [ -f "$root/$d/trace.json" ]; then node scripts/trace-summarize.cjs "$root/$d/trace.json" > "$root/$d/analysis.txt" 2>&1; fi
  grep -h "^PLANET-WINDOW\|^GC-WINDOW\|^VEG-WINDOW\|^INSTANCED-WINDOW" "$root/$d"/batch-*.txt > "$root/$d.draws.log" 2>/dev/null || true
  node scripts/check-draw-counts.cjs "$root/$d.draws.log" > "$root/$d.draw-check.txt" 2>&1 || true
  grep -h "^GATE_RUN\|^INSTANCED-WINDOW\|^ATLAS-CULL-WINDOW\|^GC-WINDOW\|^VEG-WINDOW\|^SPIKES-WINDOW" "$root/$d"/batch-*.txt > "$root/$d.log" 2>/dev/null || true
done
exit 0
