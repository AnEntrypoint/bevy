#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
export RTS_OUT=${RTS_OUT:-/workspace/tmp/bevy/next/s3/unitsx}
export PLAYWRIGHT_DIR=${PLAYWRIGHT_DIR:-/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core}
bash scripts/rts-wasm-cargo.sh && bash scripts/rts-wasm-bindgen.sh || exit 1
for v in "x1|&linear=1" "x2|&linear=1&sun=1750"; do
  name=${v%%|*}; extra=${v#*|}
  mkdir -p "$RTS_OUT/$name"
  RTS_EXTRA="$extra" bash scripts/rts-capture-lane.sh 4.5 64 64 >/dev/null 2>&1
  cp "$RTS_OUT"/lane-4.5/tick-0064.* "$RTS_OUT/$name/"
  echo VARIANT $name $extra
done
echo UNITSX_DONE
