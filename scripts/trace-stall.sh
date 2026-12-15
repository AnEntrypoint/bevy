#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
gpu=${1:?gpu: nvidia or amd}
icd=${2:?icd json}
out=${TRACE_OUT_DIR:-/workspace/tmp/bevy/next/traces/$gpu}
max=${TRACE_MAX_RUNS:-12}
port_base=9500
[ "$gpu" = amd ] && port_base=9600
mkdir -p "$out"
for n in $(seq 1 "$max"); do
  WITNESS_HIDE=1 WITNESS_TRACE=1 WITNESS_TRACE_OUT="$out/stall-$n.json" EXPECT_GPU=$gpu VK_ICD_FILENAMES=$icd RELAY_PORT=$((port_base + n)) timeout 400 node scripts/live-buy-witness.cjs > "$out/run-$n.txt" 2>&1
  rc=$?
  echo "run $n rc=$rc" >> "$out/summary.txt"
  if [ -f "$out/stall-$n.json" ]; then echo STALL_CAPTURED "$out/stall-$n.json" >> "$out/summary.txt"; break; fi
  pkill -f playwright_chromiumdev_profile 2>/dev/null; pkill -f nostr-relay.cjs 2>/dev/null; sleep 2
done
echo TRACE_DONE >> "$out/summary.txt"
