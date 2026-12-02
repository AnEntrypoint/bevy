#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-compare-subset.sh <lane>}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference/frames-lane-$lane
sub=$out/ref-subset-$lane
rm -rf "$sub" && mkdir -p "$sub"
for f in "$out/lane-$lane"/tick-*.png; do [ -f "$f" ] && ln -s "$ref/$(basename "$f")" "$sub/$(basename "$f")"; done
count=$(ls "$sub" | wc -l)
node /workspace/oscraft/scripts/reference/compare-frames.mjs "$sub" "$out/lane-$lane" 0.5 > "$out/compare-part-$lane.out" 2>&1
echo COMPARE_SUBSET $lane frames $count rc $? $(tail -1 "$out/compare-part-$lane.out" | cut -c1-160)
