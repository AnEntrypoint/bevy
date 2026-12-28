#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${1:?usage: planet-capture-fast.sh <tag>}
out=${FAST_OUT:-/workspace/tmp/bevy/next/planet-fast}
refs=${PLANET_REFS:-/workspace/tmp/bevy/next/planet-match}
port=${FAST_PORT:-9420}
while python3 -c 'import socket,sys; s=socket.socket(); s.bind(("127.0.0.1", int(sys.argv[1])))' "$port" 2>/dev/null; [ $? -ne 0 ]; do port=$((port + 1)); done
pw=${PLAYWRITER_BIN:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
mkdir -p "$out"
: > "$out/summary.txt"
stamp() { echo "$1 $(date +%s)" >> "$out/summary.txt"; }
sha=${FAST_SHA:-$(git rev-parse HEAD)}
wasm_inputs="src crates/planet crates/world assets wasm-viewer Cargo.toml Cargo.lock vendor scripts/build-wasm.sh scripts/wasm-strip.cjs scripts/wasm-glue-labels.cjs scripts/pack-planet-assets.cjs web/wasm-index.html web/wasm-boot.js web/planet-host.mjs web/pump-worker.js web/favicon.svg web/inspector.js web/status.json"
artifact_run() {
  gh run list --workflow planet-wasm.yml --limit 300 --json databaseId,headSha,conclusion -q '.[] | select(.conclusion=="success") | [.databaseId, .headSha] | @tsv' | while IFS=$'\t' read -r id built; do
    if git cat-file -e "$built^{commit}" 2>/dev/null && git cat-file -e "$sha^{commit}" 2>/dev/null && git diff --quiet "$built" "$sha" -- $wasm_inputs; then echo "$id $built"; break; fi
  done
}
cached=$(for d in "${WASM_CACHE:-/workspace/tmp/bevy/next/planet-wasm-cache}"/*/; do [ -f "$d/.complete" ] && [ -f "$d/built" ] || continue; b=$(cat "$d/built"); if git cat-file -e "$b^{commit}" 2>/dev/null && git diff --quiet "$b" "$sha" -- $wasm_inputs; then echo "$(basename "$d") $b"; break; fi; done)
found=${FAST_WASM_DIR:+local $sha}
found=${found:-${cached:-$(artifact_run)}}
[ -n "$found" ] || { echo "NO_ARTIFACT for $sha (single check, not polling)" >> "$out/summary.txt"; exit 3; }
run_id=${found%% *}
echo "ARTIFACT run=$run_id built=${found##* } head=$sha" >> "$out/summary.txt"
stamp ARTIFACT_READY
cache="${FAST_WASM_DIR:-${WASM_CACHE:-/workspace/tmp/bevy/next/planet-wasm-cache}/$run_id}"
if [ -n "${FAST_WASM_DIR:-}" ] && [ ! -f "$cache/.complete" ]; then
  echo "LOCAL_BUILD_INCOMPLETE $cache has no .complete; a local build is never deleted or replaced" >> "$out/summary.txt"
  exit 3
fi
if [ ! -f "$cache/.complete" ]; then
  rm -rf "$cache" && mkdir -p "$cache"
  gh run download "$run_id" -n planet-wasm -D "$cache" && echo "${found##* }" > "$cache/built" && touch "$cache/.complete"
fi
[ -d "$cache/assets" ] || cp -r assets "$cache/assets"
serve_root=$(mktemp -d)
mkdir -p "$serve_root/web"
ln -s "$cache" "$serve_root/web/wasm"
stamp ARTIFACT_DOWNLOADED
SERVE_ROOT="$serve_root" PORT="$port" python3 scripts/serve-wasm.py > "$out/serve-$tag.log" 2>&1 &
srv=$!
trap 'kill $srv 2>/dev/null || true; rm -rf "$serve_root"' EXIT
for _ in $(seq 60); do
  [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/wasm/index.html")" = "200" ] && break
  sleep 1
done
stamp CAPTURE_START
run_gpu() {
  local gpu=$1 icd=$2 gate=$3 poses=$4
  if [ -z "$poses" ]; then return 0; fi
  local spec="$out/spec-$tag-$gpu.json"
  POSES="$poses" python3 - "$spec" "$gpu" "$tag" "$port" "$out" > /dev/null <<'PY'
import json, os, sys
spec, gpu, tag, port, out = sys.argv[1:6]
runs = []
def query_suffix(pose):
    q = os.environ.get('FAST_QUERY', '')
    if pose == 'flight' and 'inspector=' not in q and os.environ.get('FAST_INSPECTOR', '1') != '0':
        q += '&inspector=1'
    elif pose == 'flight' and 'gputimer=' not in q:
        q += '&gputimer=1'
    return q
for pose in os.environ["POSES"].split(","):
    name = f"{tag}-{gpu}-{pose}"
    runs.append({"url": f"http://127.0.0.1:{port}/web/wasm/index.html?pose={pose}&still=1{query_suffix(pose)}", "doneAttr": ("fixed:%d" % int(os.environ.get("FLIGHT_SECONDS", "120"))) if pose == "flight" else "poseSettled", "shot": f"{out}/shot-{name}.png", "name": name})
json.dump(runs, open(spec, "w"))
PY
  PLAYWRITER_CLIENTLESS_MS=900000 PLAYWRITER_PROJECT_DIR="$gate" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium \
    DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth "$pw" start >/dev/null 2>&1 || true
  sleep 3
  if [ "${FAST_PROFILE:-}" = attach ]; then
    names="$cache-names/bevy-jayzee-wasm.names"
    [ -f "$names" ] || gh run download "$run_id" -n planet-wasm-names -D "$cache-names" > /dev/null 2>&1 || echo "PROFILE_NO_NAMES run=$run_id" >> "$out/summary.txt"
    ( sleep "${FAST_PROFILE_DELAY:-20}"; timeout $(( ${FAST_PROFILE_SECONDS:-80} + ${FAST_PROFILE_DELAY:-0} + 1500 )) node scripts/profile-startup.cjs --gate="$gate" --attachUrl=pose=flight --delayAfterReadyMs=$(( ${FAST_PROFILE_DELAY:-0} * 1000 )) --seconds="${FAST_PROFILE_SECONDS:-80}" --names="$names" --out="$out/profile-attach-$gpu" > "$out/profile-attach-$gpu.txt" 2>&1 || echo "PROFILE_ATTACH_FAILED $gpu" >> "$out/summary.txt" ) &
    attach_pid=$!
  fi
  if [ -n "${FAST_PROFILE:-}" ] && [ "${FAST_PROFILE:-}" != attach ]; then
    names="$cache-names/bevy-jayzee-wasm.names"
    [ -f "$names" ] || gh run download "$run_id" -n planet-wasm-names -D "$cache-names" > /dev/null 2>&1 || echo "PROFILE_NO_NAMES run=$run_id" >> "$out/summary.txt"
    gate_port=$(cat "$gate/.playwriter/debug-port" 2>/dev/null)
    for _ in $(seq 1 90); do
      [ -n "$gate_port" ] && curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$gate_port/json/version" | grep -q 200 && break
      sleep 1
    done
    url=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[0]["url"])' "$spec")
    timeout $(( ${FAST_PROFILE_SECONDS:-60} + 120 )) node scripts/profile-startup.cjs --gate="$gate" --port="$gate_port" --url="$url" --names="$names" --seconds=${FAST_PROFILE_SECONDS:-60} --afterReadyMs=${FAST_PROFILE_AFTER_MS:-4000} --out="$out/profile-$tag-$gpu" > "$out/profile-$tag-$gpu.txt" 2>&1 || echo "PROFILE_FAILED $gpu" >> "$out/summary.txt"
  fi
  if [ "${FAST_PROFILE:-}" = only ]; then return 0; fi
    INSPECTOR_SHOT="$out/inspector-performance-$tag-$gpu.png" timeout "${BATCH_TIMEOUT:-480}" node scripts/gate-session-run.cjs planet-batch "$gate" "$spec" > "$out/batch-$tag-$gpu.txt" 2>&1 || echo "BATCH_FAILED $gpu" >> "$out/summary.txt"
    if [ -n "${attach_pid:-}" ]; then wait "$attach_pid" 2>/dev/null || true; attach_pid=; fi
  { grep -c GATE_RUN "$out/batch-$tag-$gpu.txt" || true; } | sed "s/^/GATE_RUNS $gpu /" >> "$out/summary.txt"
  sleep 2
}
run_gpu nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy "${FAST_POSES_NVIDIA-flight,orbit,high}"
[[ " ${LOCAL_GPUS:-nvidia} " != *" amd "* ]] || run_gpu amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy "${FAST_POSES_AMD-flight,orbit}"
stamp CAPTURE_END
for gpu in ${LOCAL_GPUS:-nvidia}; do if [ "$gpu" = nvidia ]; then plist="${FAST_POSES_NVIDIA-flight,orbit,high}"; else plist="${FAST_POSES_AMD-flight,orbit}"; fi; for pose in $(echo "$plist" | tr , ' '); do
  shot="$out/shot-$tag-$gpu-$pose.png"
  if [ "$pose" = orbit ] || [ "$pose" = flight ]; then
    [ -f "$shot" ] && echo "REGION $tag $gpu $pose NO_REFERENCE (stats only)" >> "$out/summary.txt"
  elif [ -f "$shot" ] && [ ! -f "$refs/spoint-m13-$gpu-$pose.png" ]; then
    echo "REGION $tag $gpu $pose NO_REFERENCE (stats only)" >> "$out/summary.txt"
  elif [ -f "$shot" ]; then
    echo "REGION $tag $gpu $pose $(python3 scripts/planet-regions.py "$shot" "$refs/spoint-m13-$gpu-$pose.png" "$out/regions-$tag-$gpu-$pose.json" 2>&1 | tail -1)" >> "$out/summary.txt"
  else
    echo "REGION $tag $gpu $pose MISSING" >> "$out/summary.txt"
  fi
done; done
window_lines="$out/inspector-window.log"
: > "$window_lines"
for f in "$out"/batch-*.txt; do grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^INSPECTOR-TAB\|^INSPECTOR-SHOT\|^STARTUP-READ" "$f" >> "$window_lines" || true; done
if [ -n "${FAST_PROFILE:-}" ]; then
  echo "INSPECTOR_FIGURES_RC skipped profile-only" >> "$out/summary.txt"
elif grep -q "^INSPECTOR-TAB" "$window_lines"; then
  rc=0; node scripts/check-inspector-figures.cjs "$window_lines" > "$out/inspector-check.txt" 2>&1 || rc=$?
  echo "INSPECTOR_FIGURES_RC $rc" >> "$out/summary.txt"
else
  echo "INSPECTOR_FIGURES_RC 1 no INSPECTOR-TAB records" >> "$out/summary.txt"
fi
if grep -h "^PAGE_ERRORS" "$out"/batch-*.txt "$out"/matrix-*.txt 2>/dev/null | grep -q '"count":[1-9]'; then echo "PAGE_ERRORS_FAIL" >> "$out/summary.txt"; fi
echo FAST_DONE >> "$out/summary.txt"
! grep -q "^PAGE_ERRORS_FAIL" "$out/summary.txt"
