#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
stop_run() { [ -n "${wpid:-}" ] && kill -- -"$wpid" 2>/dev/null; true; }
out=${AMD_BATCH_OUT:-/workspace/tmp/bevy/next/amd-hidden-batch}
runs=${AMD_BATCH_RUNS:-30}
mkdir -p "$out"
: > "$out/summary.txt"
clean() {
  stop_run

  sleep 2
}
clean
for n in $(seq 1 "$runs"); do
  start=$(date +%s)
  WITNESS_HIDE=1 EXPECT_GPU=amd VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/radeon_icd.json RELAY_PORT=$((9000 + n)) setsid timeout 400 node scripts/live-buy-witness.cjs > "$out/run-$n.txt" 2>&1 & wpid=$!
  wait "$wpid"
  rc=$?
  end=$(date +%s)
  if [ "$rc" = 124 ]; then verdict=STALL
  elif grep -q LIVE_BUY_PASS "$out/run-$n.txt"; then verdict=PASS
  else verdict=FAIL; fi
  echo "run $n $verdict rc=$rc secs=$((end - start))" >> "$out/summary.txt"
  clean
done
echo BATCH_DONE >> "$out/summary.txt"
