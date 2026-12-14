#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${1:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
band=${2:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
ticks=${3:?usage: rts-capture-band.sh <out-dir> <z,halfWidth,xMin,xMax> <tick,tick,...>}
node scripts/rts-capture-band.cjs "$out" "$band" "$ticks"
rc=$?
echo BAND_RC $rc
exit $rc
