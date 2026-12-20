#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
build=$1
out=$2
scenarios=${HITCH_SCENARIOS:-first flight cruise turn}
mkdir -p "$out"
: > "$out/summary.txt"
[ -f "$build/.complete" ] || { echo "HITCH-SCAN-FAIL $build has no .complete" | tee -a "$out/summary.txt"; exit 1; }
[ -d "$build/assets" ] || cp -r assets "$build/assets"
root=$(mktemp -d)
mkdir -p "$root/web"
ln -s "$build" "$root/web/wasm"
port=${HITCH_PORT:-9650}
while python3 -c 'import socket,sys; s=socket.socket(); s.bind(("127.0.0.1", int(sys.argv[1])))' "$port" 2>/dev/null; [ $? -ne 0 ]; do port=$((port + 1)); done
SERVE_ROOT="$root" PORT="$port" python3 scripts/serve-wasm.py > "$out/serve.log" 2>&1 &
srv=$!
trap 'kill $srv 2>/dev/null; rm -rf "$root"' EXIT
for _ in $(seq 60); do [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/wasm/index.html")" = 200 ] && break; sleep 1; done
pw=${PLAYWRITER_BIN:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
scenario_query() {
  case "$1" in
    first) echo "" ;;
    flight) echo "pose=flight&still=1&atlas=1" ;;
    flightlabels) echo "pose=flight&still=1&atlas=1&labels=1" ;;
    cruise) echo "pose=cruise&still=1" ;;
    turn) echo "pose=forest&still=1&turn=3" ;;
    *) echo "$1" ;;
  esac
}
scenario_timing() {
  case "$1" in
    first|flight|flightlabels) echo "--startAfterReadyMs=0 --seconds=30" ;;
    *) echo "--startAfterReadyMs=3000 --seconds=20" ;;
  esac
}
run_gpu() {
  local gpu=$1 icd=$2 gate=$3
  for scenario in $scenarios; do
    PLAYWRITER_CLIENTLESS_MS=900000 PLAYWRITER_PROJECT_DIR="$gate" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth "$pw" start > /dev/null 2>&1 || true
    sleep 3
    local query url
    query=$(scenario_query "$scenario")
    query="$query${HITCH_EXTRA_QUERY:+${query:+&}$HITCH_EXTRA_QUERY}"
    url="http://127.0.0.1:$port/web/wasm/index.html${query:+?$query}"
    timeout 300 node scripts/hitch-scan.cjs --gate="$gate" --url="$url" $(scenario_timing "$scenario") --names="$build/bevy-jayzee-wasm.names" --out="$out/$scenario-$gpu" ${HITCH_KEEP_PROFILE:+--keepProfile=1} ${HITCH_ALLOCATIONS:+--allocations=$HITCH_ALLOCATIONS} > "$out/$scenario-$gpu.txt" 2>&1
    echo "HITCH $gpu $scenario $(grep -o 'HITCH-SCAN.*' "$out/$scenario-$gpu.txt" | head -1)" >> "$out/summary.txt"
  done
}
run_gpu nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy &
nvidia_run=$!
run_gpu amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy &
amd_run=$!
wait "$nvidia_run" "$amd_run"
cat "$out/summary.txt"
