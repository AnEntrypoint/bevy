#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
new=${FAST_SHA:?FAST_SHA is the build under test}
accepted() { awk -v pose="$1" '$1 == pose { print $2 }' scripts/image-baseline.txt; }
base=${BASE_SHA:-$(accepted high)}
base_forest=${BASE_FOREST_SHA:-$(accepted forest)}
[ -n "$base" ] && [ -n "$base_forest" ] || { echo "scripts/image-baseline.txt names no accepted commit"; exit 2; }
base_query=${BASE_QUERY-}
still_poses=${COMPARE_POSES:-forest,high}
out=${COMPARE_OUT:-/workspace/tmp/bevy/next/witness-draws-compare-$new}
rm -rf "$out"
mkdir -p "$out"
refs=$( [ -z "${NEW_WASM_DIR:-}" ] && echo "$new"; [ -z "${BASE_WASM_DIR:-}" ] && echo "$base $base_forest")
: > "$out/prefetch.txt"
[ -n "$refs" ] && { bash scripts/prefetch-wasm.sh $refs > "$out/prefetch.txt" 2>&1 || true; }
grep -q "PREFETCH DOWNLOADED" "$out/prefetch.txt" && echo "PREFETCH-INSIDE-WINDOW a build downloaded during the compare; run scripts/prefetch-wasm.sh before the gate ticket" >> "$out/summary.txt"
node scripts/check-boot-order.mjs > "$out/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$out/summary.txt"; exit 1; }
node scripts/check-inspector-reader.cjs > "$out/reader-check.txt" 2>&1 || { echo "READER_CHECK failed before capture: see reader-check.txt" > "$out/summary.txt"; exit 1; }
echo "COMPARE base_forest=$base_forest base_high=$base new=$new poses=$still_poses" >> "$out/summary.txt"
capture() {
  local arm=$1 sha=$2 poses=$3 query=$4 settle=$5
  local t0; t0=$(date +%s)
  mkdir -p "$out/$arm"
  missing=1
  for attempt in 1 2; do
  local wasm_dir=
  case "$arm" in new|nograss|notrees) wasm_dir=${NEW_WASM_DIR:-} ;; *) wasm_dir=${BASE_WASM_DIR:-} ;; esac
  FAST_WASM_DIR=$wasm_dir STABLE_SHOT=1 SETTLE_MAX_MS=$settle EXEC_TIMEOUT_MS=180000 POSE_DEADLINE_MS=$((settle + 60000)) BATCH_TIMEOUT=1000 FAST_SHA=$sha INSPECTOR_SHOT="$out/$arm/inspector-performance.png" FAST_POSES_NVIDIA=$poses FAST_POSES_AMD= FAST_QUERY="&inspector=1&atlas=1&freeze=1$query" FAST_OUT="$out/$arm" FLIGHT_SECONDS=40 timeout $((settle / 1000 + 300)) bash scripts/planet-capture-fast.sh "$arm" > "$out/$arm/run.txt" 2>&1
  missing=0
  for pose in ${poses//,/ }; do [ -f "$out/$arm/shot-$arm-nvidia-$pose.png" ] || missing=1; done
  [ "$missing" -eq 0 ] && break
  echo "RETRY $arm attempt $attempt: a pose shot is missing" >> "$out/summary.txt"
  done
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
echo "HOST_LOAD_BEFORE $(cut -d' ' -f1 /proc/loadavg)" >> "$out/summary.txt"
case ",$still_poses," in *,forest,*) capture base_forest "$base_forest" forest "$base_query" 600000 ;; esac
case ",$still_poses," in *,high,*) capture base_high "$base" high "$base_query" 600000 ;; esac
capture new "$new" "$still_poses" "${NEW_QUERY:-}" 240000
forest_strict=$(python3 - "$out" <<'PY'
import os, sys
import numpy as np
from PIL import Image
out = sys.argv[1]
paths = [os.path.join(out, "base_forest", "shot-base_forest-nvidia-forest.png"), os.path.join(out, "new", "shot-new-nvidia-forest.png")]
if not all(os.path.exists(path) for path in paths):
    print("unknown")
else:
    a, b = (np.asarray(Image.open(path).convert("RGB")).astype(np.int16) for path in paths)
    d = np.abs(a - b).max(axis=2) if a.shape == b.shape else None
    print("pass" if d is not None and int((d > 8).sum()) <= 16 and int(d.max()) <= 8 else "fail")
PY
)
echo "FOREST_STRICT $forest_strict" >> "$out/summary.txt"
if [ "$forest_strict" != pass ]; then
  case ",$still_poses," in *,forest,*) [ "${GRASS_MASK:-1}" != 0 ] && capture nograss "$new" forest "${NEW_QUERY:-}&vegkinds=3" 240000 ;; esac
  case ",$still_poses," in *,forest,*) [ "${TREE_MASK:-1}" != 0 ] && capture notrees "$new" forest "${NEW_QUERY:-}&vegkinds=6" 240000 ;; esac
fi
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
    if base_img.shape != new_img.shape:
        print(f"HARNESS-ERROR size-mismatch {pose} {base_arm}={base_img.shape[1]}x{base_img.shape[0]} new={new_img.shape[1]}x{new_img.shape[0]}")
        print(f"IMAGE-POSE {pose} HARNESS-ERROR")
        verdicts.append("HARNESS-ERROR")
        continue
    d = np.abs(base_img - new_img).max(axis=2)
    changed, over8, mx = int((d > 0).sum()), int((d > 8).sum()), int(d.max())
    print(f"IMAGE {pose} {base_arm}-vs-new (changed px, px over 8, max) ({changed}, {over8}, {mx}) of {d.size}")
    verdict = "pass" if over8 <= 16 and mx <= 8 else "FAIL"
    def covered(bare):
        mask = (np.abs(new_img - bare).max(axis=2) > 0) | (np.abs(base_img - bare).max(axis=2) > 0)
        padded = np.pad(mask, 1)
        mask = np.zeros_like(mask)
        for dy in (0, 1, 2):
            for dx in (0, 1, 2):
                mask |= padded[dy:dy + d.shape[0], dx:dx + d.shape[1]]
        return mask
    if verdict == "FAIL":
        allowed = np.zeros(d.shape, dtype=bool)
        budgets = 0
        for arm, kind, env, default in (("nograss", "GRASS", "GRASS_EDGE_BUDGET", "3000"), ("notrees", "TREES", "FAR_TREE_BUDGET", "4000")):
            bare = load(arm, pose)
            if bare is None or bare.shape != new_img.shape:
                continue
            mask = covered(bare)
            flips = int(((d > 8) & mask & ~allowed).sum())
            budget = int(os.environ.get(env, default))
            print(f"IMAGE-{kind} {pose} (masked px, flips over 8 inside, budget) ({int(mask.sum())}, {flips}, {budget})")
            allowed |= mask
            budgets += budget
        if allowed.any():
            outside = np.where(allowed, 0, d)
            flips = int(((d > 8) & allowed).sum())
            out_over8, out_max = int((outside > 8).sum()), int(outside.max())
            print(f"IMAGE-MASKED {pose} (flips over 8 inside the vegetation masks, px over 8 outside, max outside) ({flips}, {out_over8}, {out_max}) budget {budgets}")
            if out_over8 <= 16 and out_max <= 8 and flips <= budgets:
                verdict = "pass"
    print(f"IMAGE-POSE {pose} {verdict}")
    verdicts.append(verdict)
print("IMAGE-RESULT " + ("pass" if all(v == "pass" for v in verdicts) else "FAIL " + ",".join(verdicts)))
PY
grep -q "^HARNESS-ERROR" "$out/summary.txt" && exit 2
grep -q "^IMAGE-RESULT pass" "$out/summary.txt" && [ "$ready" -eq 0 ]
