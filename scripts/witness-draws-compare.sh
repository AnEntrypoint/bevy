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
  local waited=0
  while [ "$(awk '{print int($1)}' /proc/loadavg)" -ge 8 ] && [ "$waited" -lt 300 ]; do sleep 10; waited=$((waited + 10)); done
  echo "LOAD_WAIT $arm seconds=$waited load=$(cut -d' ' -f1 /proc/loadavg)" >> "$out/summary.txt"
  mkdir -p "$out/$arm"
  STABLE_SHOT=1 SETTLE_MAX_MS=$settle EXEC_TIMEOUT_MS=180000 POSE_DEADLINE_MS=$((settle + 60000)) BATCH_TIMEOUT=1000 FAST_SHA=$sha INSPECTOR_SHOT="$out/$arm/inspector-performance.png" FAST_POSES_NVIDIA=$poses FAST_POSES_AMD= FAST_QUERY="&inspector=1&atlas=1&freeze=1$query" FAST_OUT="$out/$arm" FLIGHT_SECONDS=40 timeout $((settle / 1000 + 300)) bash scripts/planet-capture-fast.sh "$arm" > "$out/$arm/run.txt" 2>&1
  echo "CAPTURE $arm sha=$sha poses=$poses rc=$?" >> "$out/summary.txt"
  echo "ARM_SECONDS $arm $(( $(date +%s) - t0 ))" >> "$out/summary.txt"
  for pose in ${poses//,/ }; do
    [ -f "$out/$arm/shot-$arm-nvidia-$pose.png" ] || echo "MISSING-SHOT $arm $pose reason: $(grep -h "PHASE $arm-nvidia-$pose\|SETTLE $arm-nvidia-$pose\|PAGE ERROR\|panicked" "$out/$arm"/batch-*.txt 2>/dev/null | tail -3 | tr '\n' ' ' | cut -c1-400)" >> "$out/summary.txt"
  done
  grep -ho 'GATE_RUN {"name":"[^"]*"' "$out/$arm"/batch-*.txt 2>/dev/null | sed "s/^/CANVAS-RUN $arm /" >> "$out/summary.txt"
  grep -ho '"canvas":{[^}]*}' "$out/$arm"/batch-*.txt 2>/dev/null | sed "s/^/CANVAS $arm /" >> "$out/summary.txt"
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
case ",$still_poses," in *,forest,*) capture base_forest "$base_forest" forest "$base_query" 600000 ;; esac
case ",$still_poses," in *,high,*) capture base_high "$base" high "$base_query" 600000 ;; esac
capture new "$new" "$still_poses" "" 240000
bash scripts/check-app-ready.sh "$out/new" > "$out/app-ready.txt" 2>&1
ready=$?
echo "APP_READY_RC $ready" >> "$out/summary.txt"
python3 - "$out" "$still_poses" >> "$out/summary.txt" <<'PY'
import os, re, sys
import numpy as np
from PIL import Image
out, poses = sys.argv[1], sys.argv[2].split(",")
bases = {"forest": "base_forest", "high": "base_high"}
UNIFORM_STD = 8.0
def settled(arm, pose):
    text = ""
    d = os.path.join(out, arm)
    for name in os.listdir(d):
        if name.startswith("batch-") and name.endswith(".txt"):
            text += open(os.path.join(d, name), errors="replace").read()
    return re.search(r'SETTLE ' + re.escape(f"{arm}-nvidia-{pose}") + r' \{"settled":true', text) is not None
def load(arm, pose):
    path = os.path.join(out, arm, f"shot-{arm}-nvidia-{pose}.png")
    return np.asarray(Image.open(path).convert("RGB")).astype(np.int16) if os.path.exists(path) else None
verdicts = []
for pose in poses:
    base_arm = bases[pose]
    base_img, new_img = load(base_arm, pose), load("new", pose)
    if base_img is None or new_img is None:
        print(f"IMAGE-MISSING {pose} {base_arm}={base_img is not None} new={new_img is not None}")
        print(f"IMAGE-POSE {pose} MISSING")
        verdicts.append("MISSING")
        continue
    invalid = []
    for arm, img in ((base_arm, base_img), ("new", new_img)):
        if not settled(arm, pose):
            invalid.append(f"{arm}:not-settled")
        if float(img.std()) < UNIFORM_STD:
            invalid.append(f"{arm}:uniform(mean {img.mean():.1f} std {img.std():.1f})")
    if invalid:
        print(f"IMAGE-INVALID {pose} " + "; ".join(invalid))
        print(f"IMAGE-POSE {pose} INVALID-CAPTURE")
        verdicts.append("INVALID-CAPTURE")
        continue
    bh, bw = base_img.shape[0], base_img.shape[1]
    nh, nw = new_img.shape[0], new_img.shape[1]
    if abs(bh - nh) <= 1 and abs(bw - nw) <= 1 and (bh, bw) != (nh, nw):
        print(f"IMAGE-ALIGNED {pose} {base_arm}={bw}x{bh} new={nw}x{nh}; compared the {min(bw, nw)}x{min(bh, nh)} overlap aligned on the bottom edge")
        base_img = base_img[bh - min(bh, nh):, :min(bw, nw)]
        new_img = new_img[nh - min(bh, nh):, :min(bw, nw)]
    if base_img.shape != new_img.shape:
        print(f"IMAGE-SIZE-MISMATCH {pose} {base_arm}={base_img.shape[1]}x{base_img.shape[0]} new={new_img.shape[1]}x{new_img.shape[0]}")
        print(f"IMAGE-POSE {pose} SIZE-MISMATCH")
        verdicts.append("SIZE-MISMATCH")
        continue
    d = np.abs(base_img - new_img).max(axis=2)
    changed, over8, mx = int((d > 0).sum()), int((d > 8).sum()), int(d.max())
    print(f"IMAGE {pose} {base_arm}-vs-new (changed px, px over 8, max) ({changed}, {over8}, {mx}) of {d.size}")
    verdict = "pass" if over8 <= 16 and mx <= 8 else "FAIL"
    print(f"IMAGE-POSE {pose} {verdict}")
    verdicts.append(verdict)
print("IMAGE-RESULT " + ("pass" if all(v == "pass" for v in verdicts) else "FAIL " + ",".join(verdicts)))
PY
grep -q "^IMAGE-RESULT pass" "$out/summary.txt" && [ "$ready" -eq 0 ]
