#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-capture-lane.sh <lane>}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
ref=/workspace/tmp/oscraft/reference
tree=$(git rev-parse --short HEAD)
rm -rf "$out/lane-$lane" "$out/capture-$lane.out" "$out/compare-$lane.out"
built=$(cat "$out/wasm-ready" 2>/dev/null)
if [ -z "$built" ] || ! git diff --quiet "$built" HEAD -- wasm-rts src vendor testdata web/wasm-rts; then
  echo CAPTURE_REFUSED wasm built on ${built:-nothing} does not match $tree in the render inputs
  exit 3
fi
case "$lane" in
  4.5) idx=0 ;;
  12.5) idx=1 ;;
  20.5) idx=2 ;;
  *) echo CAPTURE_REFUSED unknown lane $lane; exit 2 ;;
esac
port=$((8092 + idx))
dbg=$((9333 + idx))
mkdir -p "$out/lane-$lane"
echo LANE_START $lane $(date +%H:%M:%S)
PORT=$port python3 scripts/serve-wasm.py > "$out/serve-$lane.out" 2>&1 &
serve=$!
/usr/lib/chromium/chromium.real --headless=new --no-sandbox --enable-unsafe-swiftshader --remote-debugging-port=$dbg --user-data-dir="$out/profile-$lane" about:blank > "$out/chrome-$lane.out" 2>&1 &
chrome=$!
for _ in $(seq 1 60); do curl -sf -o /dev/null http://127.0.0.1:$port/web/wasm-rts/index.html && curl -sf -o /dev/null http://127.0.0.1:$dbg/json/version && break; sleep 1; done
ws=$(curl -s http://127.0.0.1:$dbg/json/version | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).webSocketDebuggerUrl))")
sess=$(playwriter session new --direct "$ws" 2>&1 | sed -n 's/.*Session \([0-9]*\) created.*/\1/p')
echo SESSION $sess
captured=0
call_tick() {
  playwriter -s "$sess" -e "const OUT='$out'; const BASE='http://127.0.0.1:$port/web/wasm-rts/index.html'; const LANE='$lane'; const TICK=$1; const STEP='$2'; $(cat scripts/rts-capture-tick.js)" 2>&1
}
for tick in $(seq 0 64 1280); do
  call_tick $tick open >> "$out/capture-$lane.out"
  ready=0
  for _ in $(seq 1 75); do
    if call_tick $tick ready | grep -q "READY true"; then ready=1; break; fi
    sleep 2
  done
  [ "$ready" = 1 ] || { echo NOT_READY $tick >> "$out/capture-$lane.out"; break; }
  if call_tick $tick shot >> "$out/capture-$lane.out" && [ -s "$out/lane-$lane/$(printf 'tick-%04d' $tick).png" ]; then
    captured=$((captured+1))
  else
    echo NO_CAPTURE $tick >> "$out/capture-$lane.out"
    break
  fi
done
echo CAPTURED $captured of 21
kill $serve 2>/dev/null
kill $chrome 2>/dev/null
if [ "$captured" = 21 ]; then
  node /workspace/oscraft/scripts/reference/compare-frames.mjs "$ref/frames-lane-$lane" "$out/lane-$lane" 0.5 > "$out/compare-$lane.out" 2>&1
  echo COMPARE_LANE_$lane rc $? $(tail -1 "$out/compare-$lane.out" | cut -c1-120)
else
  echo COMPARE_LANE_$lane skipped capture incomplete
fi
echo LANE_END $lane $(date +%H:%M:%S)
echo RTS_LANE_DONE $lane
