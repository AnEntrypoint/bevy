#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/atlas-capture
mkdir -p "$root"
fail=0
run_arm() {
  local tag=$1 query=$2 rc
  FAST_POSES_NVIDIA=high FAST_POSES_AMD= FAST_QUERY="$query" FAST_OUT="$root/$tag" timeout 1500 bash scripts/planet-capture-fast.sh "$tag" > "$root/$tag.txt" 2>&1
  rc=$?
  echo "$(echo "$tag" | tr a-z A-Z)_RC $rc" >> "$root/summary.txt"
  [ "$rc" = 0 ] || fail=1
}
run_arm atlas1 '&atlas=1'
run_arm atlas0 '&atlas=0'
run_arm atlas0b '&atlas=0'
exit $fail
