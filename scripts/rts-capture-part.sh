#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-capture-part.sh <lane> <from> <to> <slot>}
from=${2:?from}
to=${3:?to}
slot=${4:?slot}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
mkdir -p "$out"
echo PART_START $lane $from $to $(date +%H:%M:%S)
RTS_OUT="$out" RTS_SLOT="$slot" bash scripts/rts-capture-lane.sh "$lane" "$from" "$to" > "$out/part-$lane-$from.out" 2>&1
rc=$?
echo PART_RC $lane $from $to $rc $(date +%H:%M:%S)
exit $rc
