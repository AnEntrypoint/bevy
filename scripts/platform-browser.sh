#!/bin/bash
set -e
export DISPLAY=${DISPLAY:-:1.0} XAUTHORITY=${XAUTHORITY:-/data/cache/srt-desktop/instances/desk1/xauth}
cd "$(dirname "$0")/.."
PW=/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project
export GPU_CHROME_ICD="${GPU_CHROME_ICD:-/usr/share/vulkan/icd.d/nvidia_icd.json}"
$PW start >/dev/null 2>&1 || { echo "playwriter-project start failed" >&2; exit 3; }
port=$($PW status --json | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const j=JSON.parse(s);if(!j.debugPort||!j.browser||!j.browser.running){process.exit(4)}console.log(j.debugPort)})') || { echo "no running project browser" >&2; exit 4; }
echo "http://127.0.0.1:$port"