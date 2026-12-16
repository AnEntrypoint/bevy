#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/flight-budget
mkdir -p "$root"
: > "$root/summary.txt"
for b in none 4; do
  dir="$root/b-$b"
  mkdir -p "$dir"
  q=""
  [ "$b" != none ] && q="&budget=$b"
  FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY="$q" FAST_OUT="$dir" timeout 900 bash scripts/planet-capture-fast.sh "fl$b" > "$dir/run.txt" 2>&1
  echo "CAPTURE budget=$b rc=$?" >> "$root/summary.txt"
  node scripts/hitch-ceiling.cjs "$dir/batch-fl$b-nvidia.txt" > "$dir/hitch.json" 2>&1
  echo "HITCH budget=$b $(grep -o '"flightP99": [0-9.]*\|"ceiling": [0-9.]*\|"verdict": "[A-Z_]*"' "$dir/hitch.json" | tr '\n' ' ')" >> "$root/summary.txt"
done
echo FLIGHT_DONE >> "$root/summary.txt"
