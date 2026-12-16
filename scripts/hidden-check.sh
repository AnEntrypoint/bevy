#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/hidden-check
mkdir -p "$out"
export DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth
RAW_TRIAL=1 RELAY_PORT=9989 timeout 400 node scripts/real-hidden-tab.cjs > "$out/hidden.txt" 2>&1
echo "HIDDEN_CHECK_RC $?" > "$out/summary.txt"
