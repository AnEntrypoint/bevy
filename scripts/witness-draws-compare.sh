#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
base=${BASE_SHA:?BASE_SHA is the build to compare against}
new=${FAST_SHA:?FAST_SHA is the build under test}
out=${COMPARE_OUT:-/workspace/tmp/bevy/next/witness-draws-compare}
rm -rf "$out"
mkdir -p "$out"
node scripts/check-boot-order.mjs > "$out/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$out/summary.txt"; exit 1; }
node scripts/check-inspector-reader.cjs > "$out/reader-check.txt" 2>&1 || { echo "READER_CHECK failed before capture: see reader-check.txt" > "$out/summary.txt"; exit 1; }
capture() {
  local arm=$1 sha=$2 poses=$3
  mkdir -p "$out/$arm"
  FAST_SHA=$sha INSPECTOR_SHOT="$out/$arm/inspector-performance.png" FAST_POSES_NVIDIA=$poses FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_OUT="$out/$arm" FLIGHT_SECONDS=60 timeout 900 bash scripts/planet-capture-fast.sh "$arm" > "$out/$arm/run.txt" 2>&1
  echo "CAPTURE $arm sha=$sha rc=$?" >> "$out/summary.txt"
  : > "$out/$arm/window.log"
  for f in "$out/$arm"/batch-*.txt; do
    [ -f "$f" ] && grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^SPIKES-WINDOW\|^INSPECTOR-READ\|^INSPECTOR-TAB\|^INSPECTOR-SHOT\|^STARTUP-READ" "$f" >> "$out/$arm/window.log"
  done
  node scripts/check-draw-counts.cjs "$out/$arm/window.log" > "$out/$arm/draw-check.txt" 2>&1
  echo "DRAW_RC $arm $?" >> "$out/summary.txt"
}
capture base "$base" flight,high
capture new "$new" flight,high
capture base2 "$base" high
bash scripts/check-app-ready.sh "$out/new" > "$out/app-ready.txt" 2>&1
ready=$?
echo "APP_READY_RC $ready" >> "$out/summary.txt"
for arm in base new; do
  echo "== $arm" >> "$out/summary.txt"
  grep -h "^PASS-TABLE\|^label |\|main_opaque\|cascade\|veg_draw\|DRAW-COUNT-RESULT" "$out/$arm/draw-check.txt" >> "$out/summary.txt"
done
python3 - "$out" >> "$out/summary.txt" <<'PY'
import sys, os
import numpy as np
from PIL import Image
out = sys.argv[1]
def shot(arm, pose):
    path = os.path.join(out, arm, f"shot-{arm}-nvidia-{pose}.png")
    return np.asarray(Image.open(path).convert("RGB")).astype(np.int16) if os.path.exists(path) else None
def diff(a, b):
    if a is None or b is None or a.shape != b.shape:
        return None
    d = np.abs(a - b).max(axis=2)
    return int((d > 0).sum()), int((d > 8).sum()), int(d.max())
floor = diff(shot("base", "high"), shot("base2", "high"))
result = diff(shot("base", "high"), shot("new", "high"))
flight = diff(shot("base", "flight"), shot("new", "flight"))
print(f"IMAGE high base-vs-base2 (changed px, px over 8, max) {floor}")
print(f"IMAGE high base-vs-new (changed px, px over 8, max) {result}")
print(f"IMAGE flight base-vs-new (moving pose, informational) {flight}")
if result is None or floor is None:
    verdict = "unknown"
elif result[0] == 0 or (result[1] <= floor[1] and result[2] <= max(floor[2], 8)):
    verdict = "pass"
else:
    verdict = "FAIL"
print(f"IMAGE-RESULT {verdict}")
PY
grep -q "^DRAW_RC new 0" "$out/summary.txt" && grep -q "^IMAGE-RESULT pass" "$out/summary.txt" && [ "$ready" -eq 0 ]
