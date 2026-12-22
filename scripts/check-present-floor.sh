#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
sha=$(git rev-parse "${1:-HEAD}")
out=${2:-/workspace/tmp/bevy/next/present-floor-${sha:0:7}}
mkdir -p "$out"
: > "$out/summary.txt"
pw=${PLAYWRITER_BIN:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
export PATH="$(dirname "$pw"):$PATH"
cache_root=${WASM_CACHE:-/workspace/tmp/bevy/next/planet-wasm-cache}
wasm_inputs="src crates/planet crates/world assets wasm-viewer Cargo.toml Cargo.lock vendor scripts/build-wasm.sh scripts/wasm-strip.cjs scripts/wasm-glue-labels.cjs scripts/pack-planet-assets.cjs web/wasm-index.html web/wasm-boot.js web/planet-host.mjs web/pump-worker.js web/favicon.svg web/inspector.js web/status.json"
dir=${FAST_WASM_DIR:-}
if [ -z "$dir" ]; then
  for d in "$cache_root"/*/; do
    [ -f "$d/.complete" ] && [ -f "$d/built" ] || continue
    b=$(cat "$d/built")
    if git cat-file -e "$b^{commit}" 2>/dev/null && git diff --quiet "$b" "$sha" -- $wasm_inputs; then dir=${d%/}; break; fi
  done
fi
if [ -z "$dir" ]; then
  found=$(gh run list --workflow planet-wasm.yml --limit 300 --json databaseId,headSha,conclusion -q '.[] | select(.conclusion=="success") | [.databaseId, .headSha] | @tsv' | while IFS=$'\t' read -r id built; do
    if git cat-file -e "$built^{commit}" 2>/dev/null && git diff --quiet "$built" "$sha" -- $wasm_inputs; then echo "$id $built"; break; fi
  done)
  [ -n "$found" ] || { echo "PRESENT-FLOOR FAIL no planet-wasm artifact for $sha" | tee -a "$out/summary.txt"; exit 1; }
  dir="$cache_root/${found%% *}"
  if [ ! -f "$dir/.complete" ]; then
    rm -rf "$dir" && mkdir -p "$dir"
    gh run download "${found%% *}" -n planet-wasm -D "$dir" && echo "${found##* }" > "$dir/built" && touch "$dir/.complete"
  fi
fi
[ -d "$dir/assets" ] || cp -r assets "$dir/assets"
root=$(mktemp -d)
mkdir -p "$root/web"
ln -s "$dir" "$root/web/wasm"
for pair in ${PRESENT_FLOOR_BUILDS:-}; do
  build_name=${pair%%=*}
  build_dir=${pair#*=}
  [ -f "$build_dir/.complete" ] || { echo "PRESENT-FLOOR FAIL build $build_name at $build_dir has no .complete" | tee -a "$out/summary.txt"; exit 1; }
  [ -d "$build_dir/assets" ] || cp -r assets "$build_dir/assets"
  ln -s "$build_dir" "$root/web/$build_name"
done
cp web/present-floor.html "$root/web/present-floor.html"
if [ -n "${PRESENT_FLOOR_GAME_WEB:-}" ]; then
  game_web=$(realpath "$PRESENT_FLOOR_GAME_WEB")
  [ -f "$game_web/game/bevy-game-wasm.js" ] || { echo "PRESENT-FLOOR FAIL $game_web/game has no WebGPU build of the game" | tee -a "$out/summary.txt"; exit 1; }
  for part in "$game_web"/*; do
    [ -e "$root/web/$(basename "$part")" ] || ln -s "$part" "$root/web/$(basename "$part")"
  done
fi
port=${PRESENT_FLOOR_PORT:-9500}
while python3 -c 'import socket,sys; s=socket.socket(); s.bind(("127.0.0.1", int(sys.argv[1])))' "$port" 2>/dev/null; [ $? -ne 0 ]; do port=$((port + 1)); done
SERVE_ROOT="$root" PORT="$port" python3 scripts/serve-wasm.py > "$out/serve.log" 2>&1 &
srv=$!
trap 'kill $srv 2>/dev/null; rm -rf "$root"' EXIT
served=
for _ in $(seq 60); do [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/present-floor.html")" = 200 ] && served=1 && break; sleep 1; done
[ -n "$served" ] || { echo "PRESENT-FLOOR all pages ENVIRONMENT the page server gave no page in 60 s: $(tail -c 300 "$out/serve.log" | tr '\n{}' ' ()')" | tee -a "$out/summary.txt"; exit 4; }
pages=${PRESENT_FLOOR_PAGES:-floor clearonly flight}
run_gpu() {
  local gpu=$1 icd=$2 gate=$3
  local runner=${PRESENT_FLOOR_RUNNER:-playwriter} probe=${PRESENT_FLOOR_PROBE:-scripts/lib/present-floor-probe.js}
  if [ "$runner" = playwriter ]; then
  mkdir -p "$gate"
  PLAYWRITER_CHROMIUM_ARGS="${PRESENT_FLOOR_CHROMIUM_ARGS:-[]}" PLAYWRITER_CLIENTLESS_MS="${PRESENT_FLOOR_CLIENTLESS_MS:-900000}" PLAYWRITER_PROJECT_DIR="$gate" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth "$pw" start > /dev/null 2>&1 || true
  sleep 3
  fi
  for entry in $pages; do
    local page=${entry%%:*} extra=
    [ "$entry" != "$page" ] && extra="&${entry#*:}"
    local url
    case "$page" in
      floor) url="http://127.0.0.1:$port/web/present-floor.html" ;;
      clearonly) url="http://127.0.0.1:$port/web/wasm/index.html?clearonly=1" ;;
      flight) url="http://127.0.0.1:$port/web/wasm/index.html?pose=flight&still=1&atlas=1" ;;
      flight-noworkers) url="http://127.0.0.1:$port/web/wasm/index.html?pose=flight&still=1&atlas=1&workers=0" ;;
      viewer) url="http://127.0.0.1:$port/web/wasm/index.html" ;;
      flight@*) url="http://127.0.0.1:$port/web/${page#flight@}/index.html?pose=flight&still=1&atlas=1" ;;
      page@*) url="http://127.0.0.1:$port/web/${page#page@}/index.html" ;;
    esac
    if [ -n "$extra" ]; then
      case "$url" in *\?*) url="$url$extra" ;; *) url="$url?${extra#&}" ;; esac
    fi
    local sid line raw probe_env fault
    probe_env=$(URL="$url" SHOT="${PRESENT_FLOOR_SHOT:+$PRESENT_FLOOR_SHOT-$gpu.png}" HOLD="${PRESENT_FLOOR_HOLD_MS:-}" SETTLE="${PRESENT_FLOOR_SETTLE_MS:-}" CATEGORIES="${PRESENT_FLOOR_CATEGORIES:-}" SHOT_DIR="${PRESENT_FLOOR_SHOT_DIR:-}" GPU="$gpu" node -e 'console.log(JSON.stringify({ URL: process.env.URL, SHOT: process.env.SHOT || undefined, HOLD_MS: process.env.HOLD || undefined, SETTLE_MS: process.env.SETTLE || undefined, CATEGORIES: process.env.CATEGORIES || undefined, SHOT_DIR: process.env.SHOT_DIR || undefined, GPU: process.env.GPU }))')
    if [ "$runner" = chrome ]; then
      raw=$(timeout "${PRESENT_FLOOR_PROBE_SECONDS:-600}" node scripts/run-probe.cjs "$probe" "$probe_env" 2>&1)
      [ $? -eq 124 ] && raw="$raw probe failed: no result after ${PRESENT_FLOOR_PROBE_SECONDS:-600} s"
      fault=$(printf '%s\n' "$raw" | grep -m1 '^ENVIRONMENT ')
      [ -n "$fault" ] && { echo "PRESENT-FLOOR $gpu $entry $fault" >> "$out/summary.txt"; return 4; }
    else
    sid=$(PLAYWRITER_PROJECT_DIR="$gate" timeout 60 "$pw" session 2>&1 | grep -o "Session [0-9]*" | grep -o "[0-9]*")
    raw=$(PLAYWRITER_PROJECT_DIR="$gate" timeout 300 playwriter -s "$sid" --timeout 280000 -e "const probeEnv = $probe_env;
$(cat "$probe")" 2>&1)
    fi
    line=$(printf '%s\n' "$raw" | grep -o 'RESULT {.*' | head -1 | cut -c8-)
    [ -z "$line" ] && line="NO-RESULT $(printf '%s' "$raw" | tr '\n' ' ' | tail -c 1600)"
    echo "PRESENT-FLOOR $gpu $entry $line" >> "$out/summary.txt"
  done
}
gpus=" ${PRESENT_FLOOR_GPUS:-nvidia amd} "
if [ "${PRESENT_FLOOR_RUNNER:-playwriter}" = chrome ]; then
  run_gpu "${PRESENT_FLOOR_CHROME_GPU:-chrome}" "" ""
  ended=$?
  cat "$out/summary.txt"
  exit "$ended"
fi
[[ $gpus == *" nvidia "* ]] && run_gpu nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy${PRESENT_FLOOR_GATE_SUFFIX:-}
[[ $gpus == *" amd "* ]] && run_gpu amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy${PRESENT_FLOOR_GATE_SUFFIX:-}
cat "$out/summary.txt"
