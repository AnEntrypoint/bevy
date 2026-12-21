#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
dir=${FAST_WASM_DIR:?FAST_WASM_DIR is the build to serve}
out=${1:?usage: check-pose-passes.sh <out> <poses> <query-a> <query-b>}
poses=${2:-high,forest}
qa=${3:-}
qb=${4:-}
mkdir -p "$out"
: > "$out/summary.txt"
pw=${PLAYWRITER_BIN:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
export PATH="$(dirname "$pw"):$PATH"
root=$(mktemp -d)
mkdir -p "$root/web"
ln -s "$dir" "$root/web/wasm"
[ -d "$dir/assets" ] || cp -r assets "$dir/assets"
dir_b=${POSE_PASS_B_DIR:-$dir}
[ -d "$dir_b/assets" ] || cp -r assets "$dir_b/assets"
ln -s "$dir_b" "$root/web/wasmb"
port=${POSE_PASS_PORT:-9480}
while python3 -c 'import socket,sys; s=socket.socket(); s.bind(("127.0.0.1", int(sys.argv[1])))' "$port" 2>/dev/null; [ $? -ne 0 ]; do port=$((port + 1)); done
SERVE_ROOT="$root" PORT="$port" python3 scripts/serve-wasm.py > "$out/serve.log" 2>&1 &
srv=$!
trap 'kill $srv 2>/dev/null; rm -rf "$root"' EXIT
for _ in $(seq 60); do [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/wasm/index.html")" = 200 ] && break; sleep 1; done
run_gpu() {
  local gpu=$1 icd=$2 gate=$3
  PLAYWRITER_CLIENTLESS_MS=900000 PLAYWRITER_PROJECT_DIR="$gate" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth "$pw" start > /dev/null 2>&1 || true
  sleep 3
  for pose in ${poses//,/ }; do
    for arm in a b b a; do
      local q=$qa
      local build=wasm
      [ "$arm" = b ] && q=$qb && build=wasmb
      local sid
      sid=$(PLAYWRITER_PROJECT_DIR="$gate" "$pw" session 2>&1 | grep -o "Session [0-9]*" | grep -o "[0-9]*")
      local url="http://127.0.0.1:$port/web/$build/index.html?pose=$pose&still=1&freeze=1&atlas=1&labels=1&gputimer=1$q"
      local line
      line=$(PLAYWRITER_PROJECT_DIR="$gate" timeout 330 playwriter -s "$sid" --timeout 310000 -e "const probeEnv = $(URL="$url" node -e 'console.log(JSON.stringify({ URL: process.env.URL }))');
$(cat scripts/lib/pose-pass-probe.js)" 2>&1 | grep -o 'RESULT {.*' | head -1 | cut -c8-)
      echo "POSE-PASSES $gpu $pose $arm $line" >> "$out/summary.txt"
    done
  done
}
run_gpu nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy &
nvidia_run=$!
run_gpu amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy &
amd_run=$!
wait "$nvidia_run" "$amd_run"
cat "$out/summary.txt"
