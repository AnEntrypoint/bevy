#!/usr/bin/env bash
set -euo pipefail

usage() {
    echo "usage: $0 <tag> <nvidia|amd> <icd.json> <gate-dir> <port>" >&2
    exit 2
}

[ "$#" -eq 5 ] || usage
tag=$1
vendor=$2
icd=$3
gate_dir=$4
port=$5

repo=$(cd "$(dirname "$0")/.." && pwd)
out=${PLANET_CAPTURE_OUT:-/workspace/tmp/bevy/next/planet-match}
pw=${PLAYWRITER_BIN:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
mkdir -p "$out"

server_pid=""
stop_server() {
    if [ -n "$server_pid" ] && kill -0 "$server_pid" 2>/dev/null; then
        kill "$server_pid" 2>/dev/null || true
        wait "$server_pid" 2>/dev/null || true
    fi
    server_pid=""
}
trap stop_server EXIT
trap 'exit 130' INT TERM

cd "$repo"
PORT="$port" python3 scripts/serve-wasm.py >"$out/serve-$tag-$vendor.log" 2>&1 &
server_pid=$!

ready=0
for _ in $(seq 60); do
    if [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/wasm/index.html")" = "200" ]; then
        ready=1
        break
    fi
    sleep 1
done
if [ "$ready" -ne 1 ]; then
    echo "server on port $port did not come up" >&2
    exit 1
fi

PLAYWRITER_PROJECT_DIR="$gate_dir" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium \
DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth "$pw" start >/dev/null 2>&1 || true
sleep 3

failed=0
for pose in high low shoreline; do
    name="$tag-$vendor-$pose"
    if ! timeout 600 node scripts/gate-session-run.cjs planet "$gate_dir" \
        "http://127.0.0.1:$port/web/wasm/index.html?pose=$pose&still=1" poseSettled \
        "$out/shot-$name.png" "$name" >"$out/b3-$name.json" 2>&1; then
        echo "capture failed: $name" >&2
        failed=1
    fi
done

stop_server
trap - EXIT
if [ -n "$server_pid" ]; then
    echo "server left running" >&2
    exit 1
fi
if [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/wasm/index.html")" = "200" ]; then
    echo "port $port still serves after stop" >&2
    exit 1
fi
exit "$failed"
