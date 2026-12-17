#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/witness-draws
rm -rf "$out"
mkdir -p "$out"
touch "$out/.start"
node scripts/check-boot-order.mjs > "$out/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$out/summary.txt"; exit 1; }
node scripts/check-inspector-reader.cjs > "$out/reader-check.txt" 2>&1 || { echo "READER_CHECK failed before capture: see reader-check.txt" > "$out/summary.txt"; exit 1; }
INSPECTOR_SHOT="$out/inspector-performance.png" FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_OUT="$out" FLIGHT_SECONDS=60 timeout 900 bash scripts/planet-capture-fast.sh draws > "$out/run.txt" 2>&1
capture=$?
: > "$out/window.log"
for f in $(find "$out" -maxdepth 1 -name 'batch-*.txt' 2>/dev/null); do
  grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^SPIKES-WINDOW\|^INSPECTOR-READ\|^INSPECTOR-TAB\|^INSPECTOR-SHOT\|^STARTUP-READ" "$f" >> "$out/window.log" || true
done
if ! bash scripts/check-app-ready.sh "$out" > "$out/app-ready.txt" 2>&1; then echo "APP_READY check failed before the checks: see app-ready.txt" >> "$out/summary.txt"; exit 1; fi
node scripts/check-draw-counts.cjs "$out/window.log" > "$out/draw-check.txt" 2>&1
draws=$?
node scripts/check-inspector-figures.cjs "$out/window.log" > "$out/inspector-check.txt" 2>&1
figures=$?
echo "CAPTURE_RC $capture DRAW_RC $draws FIGURES_RC $figures" > "$out/summary.txt"
cat "$out/draw-check.txt" "$out/inspector-check.txt" >> "$out/summary.txt"
[ "$capture" -eq 0 ] && [ "$draws" -eq 0 ] && [ "$figures" -eq 0 ]
