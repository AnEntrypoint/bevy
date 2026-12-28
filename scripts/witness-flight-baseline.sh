#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${FLIGHT_OUT:-/workspace/tmp/bevy/next/witness-flight-baseline}
rm -rf "$out"
mkdir -p "$out"
node scripts/check-boot-order.mjs > "$out/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$out/summary.txt"; exit 1; }
bash scripts/check-default-page.sh "${FAST_SHA:-HEAD}" "$out/default-page" > "$out/default-page.txt" 2>&1
default_page=$?
bash scripts/check-terrain-holes.sh "${FAST_WASM_DIR:-${FAST_SHA:-HEAD}}" "$out/terrain-holes" > "$out/terrain-holes.txt" 2>&1
terrain_holes=$?
settle_pages="viewer:pose=high&still=1&inspector=1&atlas=1&freeze=1 viewer:pose=forest&still=1&inspector=1&atlas=1&freeze=1"
PRESENT_FLOOR_HOLD_MS=${SETTLE_LIMIT_MS:-150000} PRESENT_FLOOR_PROBE=scripts/lib/settle-probe.js PRESENT_FLOOR_PAGES="$settle_pages" bash scripts/check-present-floor.sh "${FAST_SHA:-HEAD}" "$out/settle" > "$out/settle.txt" 2>&1
settle=0
[ "$(grep -c '^PRESENT-FLOOR .*"settledMs":[0-9]' "$out/settle/summary.txt" 2>/dev/null)" -eq 4 ] || settle=1
INSPECTOR_SHOT="$out/inspector-performance.png" FAST_POSES_NVIDIA=flight FAST_POSES_AMD=flight FAST_QUERY="${FLIGHT_QUERY:-&inspector=1&atlas=1}" FAST_OUT="$out" FLIGHT_SECONDS=60 timeout 1500 bash scripts/planet-capture-fast.sh draws > "$out/run.txt" 2>&1
capture=$?
: > "$out/window.log"
for f in $(find "$out" -maxdepth 1 -name 'batch-*.txt' 2>/dev/null); do
  grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^SPIKES-WINDOW\|^INSPECTOR-READ\|^INSPECTOR-TAB\|^INSPECTOR-SHOT\|^STARTUP-READ\|^PAGE_ERRORS\|^SYSTRACE-WINDOW" "$f" >> "$out/window.log" || true
done
if ! bash scripts/check-app-ready.sh "$out" > "$out/app-ready.txt" 2>&1; then echo "APP_READY check failed before the checks: see app-ready.txt" >> "$out/summary.txt"; exit 1; fi
node scripts/check-draw-counts.cjs "$out/window.log" > "$out/draw-check.txt" 2>&1
draws=$?
node scripts/check-inspector-figures.cjs "$out/window.log" > "$out/inspector-check.txt" 2>&1
figures=$?
node scripts/startup-summary.cjs "$out/window.log" > "$out/startup.txt" 2>&1
page_errors=0
grep -q '^PAGE_ERRORS.*"count":[1-9]' "$out/window.log" && page_errors=1
echo "CAPTURE_RC $capture DRAW_RC $draws FIGURES_RC $figures PAGE_ERRORS_RC $page_errors DEFAULT_PAGE_RC $default_page TERRAIN_HOLES_RC $terrain_holes SETTLE_RC $settle" > "$out/summary.txt"
grep "^TERRAIN-HOLES" "$out/terrain-holes.txt" >> "$out/summary.txt"
grep "^DEFAULT-PAGE" "$out/default-page.txt" >> "$out/summary.txt"
sed 's/^PRESENT-FLOOR/SETTLE/' "$out/settle/summary.txt" 2>/dev/null | cut -c1-1200 >> "$out/summary.txt"
conn_fail=0
for gpu in ${LOCAL_GPUS:-nvidia}; do
  batch="$out/batch-draws-$gpu.txt"
  timeouts=$(grep -c "RESULT_TIMEOUT" "$batch" 2>/dev/null)
  timeouts=${timeouts:-0}
  if [ ! -f "$batch" ] || ! grep -q '^GATE_RUN' "$batch" || grep -q '^GATE_RUN.*"error":"RESULT_TIMEOUT"' "$batch"; then
    echo "FAIL playwriter-connection $gpu: no flight GATE_RUN from the $gpu browser ($timeouts RESULT_TIMEOUT lines)" >> "$out/summary.txt"
    conn_fail=1
  fi
done
cat "$out/draw-check.txt" "$out/inspector-check.txt" >> "$out/summary.txt"
node scripts/systrace-table.cjs "$out/window.log" >> "$out/summary.txt" 2>&1 || true
[ "$default_page" -eq 0 ] && [ "$settle" -eq 0 ] && [ "$capture" -eq 0 ] && [ "$draws" -eq 0 ] && [ "$figures" -eq 0 ] && [ "$page_errors" -eq 0 ] && [ "$conn_fail" -eq 0 ]
