#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/witness-inspector
mkdir -p "$out"
export PLAYWRITER_CHROMIUM_ARGS="--enable-logging=stderr --v=0"
FAST_POSES_NVIDIA=flight,high FAST_POSES_AMD=flight,high FAST_QUERY="${WITNESS_QUERY:-&inspector=1}" FAST_OUT="$out" FLIGHT_SECONDS=60 timeout 2400 bash scripts/planet-capture-fast.sh witness > "$out/run.txt" 2>&1
echo "WITNESS_RC $?" > "$out/summary.txt"
grep -h "^PLANET\|^RENDER\|^SECTIONS\|^IDLE-WINDOW\|^INSPECTOR\|^UPDATE-\|^SCHED-\|^SPIKES-\|^GC-\\|^VEG-\\|^INSTANCED-\\|^ATLAS-CULL-\|^STARTUP" "$out"/batch-witness-*.txt > "$out/witness.log" 2>/dev/null || true
for g in nv amd; do
  src=/data/workspace/tmp/gate-$g-bevy/.playwriter
  [ -f "$src/browser.log" ] && tail -c 8000000 "$src/browser.log" > "$out/browser-$g.log"
  [ -f "$src/gate.log" ] && tail -c 2000000 "$src/gate.log" > "$out/gate-$g.log"
done
exit 0
