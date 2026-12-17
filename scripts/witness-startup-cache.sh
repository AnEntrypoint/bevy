#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
root=/workspace/tmp/bevy/next/witness-startup-cache
gate=/data/workspace/tmp/gate-nv-bevy
rm -rf "$root"
mkdir -p "$root/cold" "$root/warm"
node scripts/check-boot-order.mjs > "$root/boot-order.txt" 2>&1 || { echo "BOOT_ORDER failed before capture: see boot-order.txt" > "$root/summary.txt"; exit 1; }
stop_browser() {
  lock="$gate/chrome-profile/SingletonLock"
  target=$(readlink "$lock" 2>/dev/null || true)
  pid="${target##*-}"
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    kill "$pid"
    for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
    kill -9 "$pid" 2>/dev/null || true
  fi
  rm -f "$lock"
  sleep 2
}
capture() {
  setsid timeout 900 env FAST_OUT="$1" FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FLIGHT_SECONDS=20 bash scripts/planet-capture-fast.sh "$2" > "$1/run.txt" 2>&1 &
  cap=$!
  while kill -0 "$cap" 2>/dev/null; do
    if grep -qs "wasm boot failed\|PAGE ERROR\|panicked\|RuntimeError\|unreachable" "$1/run.txt" "$1"/batch-*.txt 2>/dev/null; then
      echo "PAGE_PANIC: the page reported an error; capture stopped early" >> "$1/summary.txt"
      kill -- -"$cap" 2>/dev/null || true
      sleep 2
      kill -9 -- -"$cap" 2>/dev/null || true
      return 1
    fi
    sleep 5
  done
  wait "$cap"
}

collect() {
  : > "$1/window.log"
  for f in $(find "$1" -maxdepth 1 -name 'batch-*.txt' 2>/dev/null); do
    grep -h "^GC-WINDOW\|^VEG-WINDOW\|^ATLAS-CULL-WINDOW\|^INSPECTOR-TAB\|^STARTUP-READ" "$f" >> "$1/window.log" || true
  done
}
stop_browser
rm -rf "$gate/chrome-profile/Default/DawnWebGPUCache" "$gate/chrome-profile/GPUPersistentCache"
capture "$root/cold" cold
cold_capture=$?
collect "$root/cold"
stop_browser
capture "$root/warm" warm
warm_capture=$?
collect "$root/warm"
stop_browser
mkdir -p "$root/profile"
timeout 600 env FAST_OUT="$root/profile" FAST_POSES_NVIDIA=flight FAST_POSES_AMD= FAST_QUERY='&inspector=1&atlas=1' FAST_PROFILE=only bash scripts/planet-capture-fast.sh profile > "$root/profile/run.txt" 2>&1
echo "profile rc=$?" >> "$root/summary.txt"
cat "$root/profile"/profile-*.txt >> "$root/summary.txt" 2>/dev/null || echo "PROFILE missing" >> "$root/summary.txt"
stop_browser
verdict=0
for arm in cold warm; do
  dir="$root/$arm"
  if [ "$arm" = cold ]; then capture_rc=$cold_capture; else capture_rc=$warm_capture; fi
  rc=0; node scripts/check-draw-counts.cjs "$dir/window.log" > "$dir/draw-check.txt" 2>&1 || rc=$?
  srv=0; node scripts/startup-summary.cjs "$dir/window.log" > "$dir/startup.txt" 2>&1 || srv=$?
  echo "$arm capture=$capture_rc draw=$rc startup=$srv" >> "$root/summary.txt"
  cat "$dir/draw-check.txt" "$dir/startup.txt" >> "$root/summary.txt"
  ar=0; bash scripts/check-app-ready.sh "$dir" > "$dir/app-ready.txt" 2>&1 || ar=$?
  cat "$dir/app-ready.txt" >> "$root/summary.txt"
  if [ "$capture_rc" -ne 0 ] || [ "$srv" -ne 0 ] || [ "$ar" -ne 0 ]; then verdict=1; fi
done
exit $verdict
