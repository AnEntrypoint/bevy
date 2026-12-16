#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/planet-fast
mkdir -p "$out"
start=$(date +%s)
timeout 1000 bash scripts/peak-mem.sh bash scripts/planet-capture-fast.sh base > "$out/peak.txt" 2>&1
rc=$?
echo "TICKET_SECONDS $(( $(date +%s) - start )) rc=$rc $(tail -1 "$out/peak.txt")" >> "$out/summary.txt"
