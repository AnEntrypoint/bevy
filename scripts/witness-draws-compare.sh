#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
new=${FAST_SHA:?FAST_SHA is the build under test}
base=${BASE_SHA:-$new}
base_query=${BASE_QUERY-&vegreach=0}
still_poses=${COMPARE_POSES:-forest,high}
out=${COMPARE_OUT:-/workspace/tmp/bevy/next/witness-draws-compare-$new}
rm -rf "$out"
mkdir -p "$out"
node scripts/check-boot-order.mjs > "$out/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$out/summary.txt"; exit 1; }
node scripts/check-inspector-reader.cjs > "$out/reader-check.txt" 2>&1 || { echo "READER_CHECK failed before capture: see reader-check.txt" > "$out/summary.txt"; exit 1; }
echo "COMPARE base=$base base_query=$base_query new=$new poses=$still_poses" >> "$out/summary.txt"
capture() {
  local arm=$1 sha=$2 poses=$3 query=$4 settle=$5
  local t0; t0=$(date +%s)
  mkdir -p "$out/$arm"
  STABLE_SHOT=1 SETTLE_MAX_MS=$settle EXEC_TIMEOUT_MS=180000 POSE_DEADLINE_MS=$((settle + 60000)) BATCH_TIMEOUT=1000 FAST_SHA=$sha INSPECTOR_SHOT="$out/$arm/inspector-performance.png" FAST_POSES_NVIDIA=$poses FAST_POSES_AMD= FAST_QUERY="&inspector=1&atlas=1&freeze=1$query" FAST_OUT="$out/$arm" FLIGHT_SECONDS=40 timeout $((settle / 1000 + 300)) bash scripts/planet-capture-fast.sh "$arm" > "$out/$arm/run.txt" 2>&1
  echo "CAPTURE $arm sha=$sha query=$query rc=$?" >> "$out/summary.txt"
  echo "ARM_SECONDS $arm $(( $(date +%s) - t0 ))" >> "$out/summary.txt"
  for pose in ${poses//,/ }; do [ -f "$out/$arm/shot-$arm-nvidia-$pose.png" ] || echo "MISSING-SHOT $arm $pose reason: $(grep -h "PHASE $arm-nvidia-$pose\|UNSETTLED $arm-nvidia-$pose\|PAGE ERROR\|panicked" "$out/$arm"/batch-*.txt 2>/dev/null | tail -2 | tr "\n" " " | cut -c1-300)" >> "$out/summary.txt"; done
  echo "HOST_LOAD $arm $(cut -d" " -f1 /proc/loadavg)" >> "$out/summary.txt"
  : > "$out/$arm/window.log"
  for f in "$out/$arm"/batch-*.txt; do
    [ -f "$f" ] && grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^SPIKES-WINDOW\|^INSPECTOR-READ\|^INSPECTOR-TAB\|^INSPECTOR-SHOT\|^STARTUP-READ" "$f" >> "$out/$arm/window.log"
    [ -f "$f" ] && grep -h "^STABLE-SHOT" "$f" >> "$out/summary.txt"
  done
  node scripts/check-draw-counts.cjs "$out/$arm/window.log" > "$out/$arm/draw-check.txt" 2>&1
  echo "DRAW_RC $arm $?" >> "$out/summary.txt"
}
quiet=0
while [ "$quiet" -lt 60 ] && [ "$(awk '{print int($1)}' /proc/loadavg)" -ge 6 ]; do sleep 5; quiet=$((quiet + 5)); done
echo "QUIET_WAIT seconds=$quiet load=$(cut -d" " -f1 /proc/loadavg)" >> "$out/summary.txt"
capture base "$base" "$still_poses" "$base_query" 600000
capture new "$new" "$still_poses" "" 240000
bash scripts/check-app-ready.sh "$out/new" > "$out/app-ready.txt" 2>&1
ready=$?
echo "APP_READY_RC $ready" >> "$out/summary.txt"
for arm in base new; do
  echo "== $arm" >> "$out/summary.txt"
  grep -h "^PASS-TABLE\|^label |\|main_opaque\|cascade\|veg_draw\|DRAW-COUNT-RESULT" "$out/$arm/draw-check.txt" >> "$out/summary.txt"
done
python3 - "$out" "$still_poses" >> "$out/summary.txt" <<'PY'
import sys, os
import numpy as np
from PIL import Image
out, poses = sys.argv[1], sys.argv[2].split(",")
FLOOR_OVER8_MAX = int(os.environ.get("COMPARE_FLOOR_MAX", "64"))
def shot(arm, pose):
    path = os.path.join(out, arm, f"shot-{arm}-nvidia-{pose}.png")
    return np.asarray(Image.open(path).convert("RGB")).astype(np.int16) if os.path.exists(path) else None
def diff(a, b):
    if a is None or b is None or a.shape != b.shape:
        return None
    d = np.abs(a - b).max(axis=2)
    return int((d > 0).sum()), int((d > 8).sum()), int(d.max())
def veg_draws(arm):
    path = os.path.join(out, arm, "draw-check.txt")
    rows = [line for line in open(path) if line.startswith("veg_draw |")] if os.path.exists(path) else []
    return float(rows[0].split("|")[2]) if rows else None
verdicts = []
for pose in poses:
    base2_path = os.path.join(out, "base2", f"shot-base2-nvidia-{pose}.png")
    floor = diff(shot("base", pose), shot("base2", pose)) if os.path.exists(base2_path) else (0, 0, 0)
    if not os.path.exists(base2_path):
        print(f"FLOOR-UNMEASURED {pose} base2 not captured; floor taken as zero")
    result = diff(shot("base", pose), shot("new", pose))
    print(f"IMAGE {pose} base-vs-base2 (changed px, px over 8, max) {floor if os.path.exists(base2_path) else 'unmeasured'}")
    print(f"IMAGE {pose} base-vs-new (changed px, px over 8, max) {result}")
    if result is None or floor is None:
        verdict = "MISSING"
        print(f"IMAGE-MISSING {pose} base={shot('base', pose) is not None} base2={shot('base2', pose) is not None} new={shot('new', pose) is not None}")
    elif floor[1] > FLOOR_OVER8_MAX:
        verdict = "NONDETERMINISTIC"
    elif result[1] <= max(floor[1], FLOOR_OVER8_MAX // 4) and result[2] <= max(floor[2], 8):
        verdict = "pass"
    else:
        verdict = "FAIL"
    print(f"IMAGE-POSE {pose} {verdict}")
    verdicts.append(verdict)
print(f"IMAGE flight base-vs-new (moving pose, informational) {diff(shot('base', 'flight'), shot('new', 'flight'))}")
before, after = veg_draws("base"), veg_draws("new")
print(f"VEG-DRAWS base {before} new {after}")
print("VEG-DRAWS-RESULT " + ("pass" if before is not None and after is not None and after <= before else "FAIL"))
print("IMAGE-RESULT " + ("pass" if verdicts and all(v == "pass" for v in verdicts) else "FAIL " + ",".join(verdicts)))
PY
grep -q "^IMAGE-RESULT pass" "$out/summary.txt" && [ "$ready" -eq 0 ]
