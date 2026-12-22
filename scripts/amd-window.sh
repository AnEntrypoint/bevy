#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
base_run=${BASE_RUN:?baseline game-web run id}
skip_run=${SKIP_RUN:?skip-acquire game-web run id}
art=/workspace/tmp/bevy/next/window-artifacts
out=/workspace/tmp/bevy/next/window
mkdir -p "$out"
: > "$out/summary.txt"
if ! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/radeon_icd.json node scripts/gpu-probe.cjs > "$out/probe.txt" 2>&1; then
  echo PROBE_FAILED_FAST >> "$out/summary.txt"
  cat "$out/probe.txt" >> "$out/summary.txt"
  exit 3
fi
echo PROBE_OK >> "$out/summary.txt"
rm -rf "$art"; mkdir -p "$art/base" "$art/skip"
download() {
  for attempt in 1 2 3; do
    rm -rf "$2"; mkdir -p "$2"
    gh run download "$1" --repo AnEntrypoint/bevy -n game-web -D "$2" && { [ -f "$2/bevy-game-wasm.js" ] || [ -f "$2/bevy-game-gl.js" ]; } && return 0
    sleep 20
  done
  echo "DOWNLOAD_FAILED $3 run $1" >> "$out/summary.txt"
  return 1
}
download "$base_run" "$art/base" base || exit 1
download "$skip_run" "$art/skip" skip || exit 1
swap() { rm -rf web/game && mkdir -p web/game && cp -r "$1"/. web/game/; git checkout -- web/game/.gitignore 2>/dev/null; true; }
echo PHASE trace-baseline >> "$out/summary.txt"
swap "$art/base"
TRACE_OUT_DIR="$out/trace" TRACE_MAX_RUNS=12 bash scripts/trace-stall.sh amd /usr/share/vulkan/icd.d/radeon_icd.json
cat "$out/trace/summary.txt" >> "$out/summary.txt" 2>/dev/null
echo PHASE batch-skip-acquire >> "$out/summary.txt"
swap "$art/skip"
AMD_BATCH_OUT="$out/batch" AMD_BATCH_RUNS=30 bash scripts/amd-hidden-batch.sh
cat "$out/batch/summary.txt" >> "$out/summary.txt" 2>/dev/null
echo WINDOW_DONE >> "$out/summary.txt"
