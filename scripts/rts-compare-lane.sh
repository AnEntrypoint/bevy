#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-compare-lane.sh <lane>}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference/frames-lane-$lane
n=$(ls "$out/lane-$lane"/tick-*.png 2>/dev/null | wc -l)
if [ "$n" != 21 ]; then
  echo COMPARE_REFUSED $n of 21 frames present
  exit 3
fi
node /workspace/oscraft/scripts/reference/compare-frames.mjs "$ref" "$out/lane-$lane" 0.5 > "$out/compare-$lane.out" 2>&1
echo COMPARE_LANE_$lane rc $? $(tail -1 "$out/compare-$lane.out" | cut -c1-120)
python3 scripts/rts-regions.py "$ref/tick-1280.png" "$out/lane-$lane/tick-1280.png" "$out/diff-$lane-tick1280.png" > "$out/regions-$lane.out" 2>&1
echo REGIONS_RC $?
echo RTS_COMPARE_DONE $lane
