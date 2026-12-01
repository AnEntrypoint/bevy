#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-compare-lane.sh <lane>}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference/frames-lane-$lane
tol=${RTS_TOLERANCE:-10}
python3 scripts/rts-lane-mae.py "$ref" "$out/lane-$lane" testdata/duel-routes/duel-routes.hashes "$out/check-$lane.json" "$tol" > "$out/compare-$lane.out" 2>&1
rc=$?
tail -1 "$out/compare-$lane.out"
echo COMPARE_LANE_$lane rc $rc
echo RTS_COMPARE_DONE $lane
