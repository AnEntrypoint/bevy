#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/witness-draws
rm -rf "$out"
mkdir -p "$out"
touch "$out/.start"
FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_OUT="$out" FLIGHT_SECONDS=60 timeout 900 bash scripts/planet-capture-fast.sh draws > "$out/run.txt" 2>&1
capture=$?
: > "$out/window.log"
for f in $(find "$out" -maxdepth 1 -name 'batch-*.txt' 2>/dev/null); do
  grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^SPIKES-WINDOW" "$f" >> "$out/window.log" || true
done
node scripts/check-draw-counts.cjs "$out/window.log" > "$out/draw-check.txt" 2>&1
check=$?
echo "CAPTURE_RC $capture CHECK_RC $check" > "$out/summary.txt"
cat "$out/draw-check.txt" >> "$out/summary.txt"
[ "$capture" -eq 0 ] && [ "$check" -eq 0 ]
