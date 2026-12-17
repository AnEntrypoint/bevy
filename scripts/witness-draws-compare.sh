#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
new=${FAST_SHA:?FAST_SHA is the build under test}
base=${BASE_SHA:?BASE_SHA is the pre-redesign high reference}
base_forest=${BASE_FOREST_SHA:?BASE_FOREST_SHA is the forest reference with the panic fix}
base_query=${BASE_QUERY-&vegreach=0}
still_poses=${COMPARE_POSES:-forest,high}
out=${COMPARE_OUT:-/workspace/tmp/bevy/next/witness-draws-compare-$new}
rm -rf "$out"
mkdir -p "$out"
node scripts/check-boot-order.mjs > "$out/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$out/summary.txt"; exit 1; }
node scripts/check-inspector-reader.cjs > "$out/reader-check.txt" 2>&1 || { echo "READER_CHECK failed before capture: see reader-check.txt" > "$out/summary.txt"; exit 1; }
echo "COMPARE base_forest=$base_forest base_high=$base new=$new poses=$still_poses" >> "$out/summary.txt"
capture() {
  local arm=$1 sha=$2 poses=$3 query=$4 settle=$5
  local t0; t0=$(date +%s)
  mkdir -p "$out/$arm"
  STABLE_SHOT=1 SETTLE_MAX_MS=$settle EXEC_TIMEOUT_MS=180000 POSE_DEADLINE_MS=$((settle + 60000)) BATCH_TIMEOUT=1000 FAST_SHA=$sha INSPECTOR_SHOT="$out/$arm/inspector-performance.png" FAST_POSES_NVIDIA=$poses FAST_POSES_AMD= FAST_QUERY="&inspector=1&atlas=1&freeze=1$query" FAST_OUT="$out/$arm" FLIGHT_SECONDS=40 timeout $((settle / 1000 + 300)) bash scripts/planet-capture-fast.sh "$arm" > "$out/$arm/run.txt" 2>&1
  echo "CAPTURE $arm sha=$sha poses=$poses rc=$?" >> "$out/summary.txt"
  echo "ARM_SECONDS $arm $(( $(date +%s) - t0 ))" >> "$out/summary.txt"
  for pose in ${poses//,/ }; do
    [ -f "$out/$arm/shot-$arm-nvidia-$pose.png" ] || echo "MISSING-SHOT $arm $pose reason: $(grep -h "PHASE $arm-nvidia-$pose\|SETTLE $arm-nvidia-$pose\|PAGE ERROR\|panicked" "$out/$arm"/batch-*.txt 2>/dev/null | tail -3 | tr '\n' ' ' | cut -c1-400)" >> "$out/summary.txt"
  done
  echo "HOST_LOAD $arm $(cut -d' ' -f1 /proc/loadavg)" >> "$out/summary.txt"
  : > "$out/$arm/window.log"
  for f in "$out/$arm"/batch-*.txt; do
    [ -f "$f" ] && grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^SPIKES-WINDOW\|^INSPECTOR-READ\|^INSPECTOR-TAB\|^INSPECTOR-SHOT\|^STARTUP-READ\|^SETTLE" "$f" >> "$out/$arm/window.log"
  done
  node scripts/check-draw-counts.cjs "$out/$arm/window.log" > "$out/$arm/draw-check.txt" 2>&1
  echo "DRAW_RC $arm $?" >> "$out/summary.txt"
}
quiet=0
while [ "$quiet" -lt 60 ] && [ "$(awk '{print int($1)}' /proc/loadavg)" -ge 6 ]; do sleep 5; quiet=$((quiet + 5)); done
echo "QUIET_WAIT seconds=$quiet load=$(cut -d' ' -f1 /proc/loadavg)" >> "$out/summary.txt"
capture base_forest "$base_forest" forest "$base_query" 600000
capture base_high "$base" high "$base_query" 600000
capture new "$new" "$still_poses" "" 240000
bash scripts/check-app-ready.sh "$out/new" > "$out/app-ready.txt" 2>&1
ready=$?
echo "APP_READY_RC $ready" >> "$out/summary.txt"
python3 - "$out" >> "$out/summary.txt" <<'PY'
import os, sys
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
verdicts = []
for pose, base_arm in (("forest", "base_forest"), ("high", "base_high")):
    base_img = shot(base_arm, pose)
    new_img = shot("new", pose)
    result = diff(base_img, new_img)
    print(f"IMAGE {pose} {base_arm}-vs-new (changed px, px over 8, max) {result}")
    if base_img is None or new_img is None:
        verdict = "MISSING"
        print(f"IMAGE-MISSING {pose} {base_arm}={base_img is not None} new={new_img is not None}")
    elif result[1] <= 16 and result[2] <= 8:
        verdict = "pass"
    else:
        verdict = "FAIL"
    print(f"IMAGE-POSE {pose} {verdict}")
    verdicts.append(verdict)
print("IMAGE-RESULT " + ("pass" if all(v == "pass" for v in verdicts) else "FAIL " + ",".join(verdicts)))
PY
grep -q "^IMAGE-RESULT pass" "$out/summary.txt" && [ "$ready" -eq 0 ]
