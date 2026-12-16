#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/atlas-capture
mkdir -p "$root"
FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_QUERY='&atlas=1' FAST_OUT="$root/atlas1" timeout 1500 bash scripts/planet-capture-fast.sh atlas1 > "$root/atlas1.txt" 2>&1
echo "ATLAS1_RC $?" > "$root/summary.txt"
FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_QUERY='&atlas=0' FAST_OUT="$root/atlas0" timeout 1500 bash scripts/planet-capture-fast.sh atlas0 > "$root/atlas0.txt" 2>&1
echo "ATLAS0_RC $?" >> "$root/summary.txt"
FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_QUERY='&atlas=0' FAST_OUT="$root/atlas0b" timeout 1500 bash scripts/planet-capture-fast.sh atlas0b > "$root/atlas0b.txt" 2>&1
echo "ATLAS0B_RC $?" >> "$root/summary.txt"
exit 0
