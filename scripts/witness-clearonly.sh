#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/witness-clearonly
gate=/data/workspace/tmp/gate-nv-bevy
rm -rf "$root"
mkdir -p "$root/flight" "$root/clear"
node scripts/check-boot-order.mjs > "$root/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$root/summary.txt"; exit 1; }
stop_browser() {
  lock="$gate/chrome-profile/SingletonLock"
  target=$(readlink "$lock" 2>/dev/null || true)
  pid="\${target##*-}"
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    kill "$pid"
    for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
    kill -9 "$pid" 2>/dev/null || true
  fi
  rm -f "$lock"
  sleep 2
}
collect() {
  : > "$1/window.log"
  for f in $(find "$1" -maxdepth 1 -name 'batch-*.txt' 2>/dev/null); do
    grep -h "^GC-WINDOW" "$f" >> "$1/window.log" || true
  done
}
stop_browser
FAST_OUT="$root/flight" FAST_INSPECTOR=0 FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&atlas=1' FLIGHT_SECONDS=40 timeout 900 bash scripts/planet-capture-fast.sh flight > "$root/flight/run.txt" 2>&1
flight_capture=$?
collect "$root/flight"
stop_browser
FAST_OUT="$root/clear" FAST_INSPECTOR=0 FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&clearonly=1' FLIGHT_SECONDS=40 timeout 900 bash scripts/planet-capture-fast.sh clear > "$root/clear/run.txt" 2>&1
clear_capture=$?
collect "$root/clear"
verdict=0
for arm_dir in "$root/flight" "$root/clear"; do
  bash scripts/check-app-ready.sh "$arm_dir" >> "$root/summary.txt" 2>&1 || verdict=1
done
node scripts/clearonly-summary.cjs "$root/flight/window.log" > "$root/flight/summary.txt" 2>&1 || true
node scripts/clearonly-summary.cjs "$root/clear/window.log" > "$root/clear/summary.txt" 2>&1 || true
{
  echo "flight capture=$flight_capture clear capture=$clear_capture"
  cat "$root/flight/summary.txt"
  cat "$root/clear/summary.txt"
} > "$root/summary.txt"
if [ "$flight_capture" -ne 0 ] || [ "$clear_capture" -ne 0 ]; then verdict=1; fi
if ! grep -q "medianIntervalMs\":[0-9]" "$root/flight/summary.txt" || ! grep -q "medianIntervalMs\":[0-9]" "$root/clear/summary.txt"; then verdict=1; fi
exit $verdict
