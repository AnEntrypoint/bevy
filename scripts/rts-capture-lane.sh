#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
lane=${1:?usage: rts-capture-lane.sh <lane> [from-tick] [to-tick]}
from=${2:-0}
to=${3:-1280}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
tree=${LANE_TREE:-$(git rev-parse --short HEAD)}
built=$(cat "$out/wasm-ready" 2>/dev/null)
if [ -z "$built" ] || ! git diff --quiet "$built" "$tree" -- wasm-rts src vendor testdata web/wasm-rts; then
  echo CAPTURE_REFUSED wasm built on ${built:-nothing} does not match $tree in the render inputs
  exit 3
fi
case "$lane" in
  4.5) idx=0 ;;
  12.5) idx=1 ;;
  20.5) idx=2 ;;
  *) echo CAPTURE_REFUSED unknown lane $lane; exit 2 ;;
esac
slot=${RTS_SLOT:-$(( (from / 64) % 7 ))}
port=$((8092 + idx * 10 + slot))
dbg=$((9333 + idx * 10 + slot))
part="$lane-$from"
mkdir -p "$out/lane-$lane"
rm -f "$out/capture-$part.out"
echo LANE_START $part $(date +%H:%M:%S)
PORT=$port python3 scripts/serve-wasm.py > "$out/serve-$part.out" 2>&1 &
serve=$!
${RTS_CHROME:-/config/.local/bin/chrome} $([ -n "${DISPLAY:-}" ] || echo --headless=new) --no-sandbox --enable-unsafe-swiftshader --remote-debugging-port=$dbg --user-data-dir="$out/profile-$part" about:blank > "$out/chrome-$part.out" 2>&1 &
chrome=$!
for _ in $(seq 1 60); do curl -sf -o /dev/null http://127.0.0.1:$port/web/wasm-rts/index.html && curl -sf -o /dev/null http://127.0.0.1:$dbg/json/version && break; sleep 1; done
ws=$(curl -s http://127.0.0.1:$dbg/json/version | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).webSocketDebuggerUrl))")
sess=$(playwriter session new --direct "$ws" 2>&1 | sed -n 's/.*Session \([0-9]*\) created.*/\1/p')
echo SESSION $sess
captured=0
expected=0
call_tick() {
  timeout_ms=10000; [ "$2" = shot ] && timeout_ms=180000
  playwriter -s "$sess" --timeout "$timeout_ms" -e "const EXTRA_QUERY='${RTS_EXTRA:-}'; const OUT='$out'; const BASE='http://127.0.0.1:$port/web/wasm-rts/index.html'; const LANE='$lane'; const TICK=$1; const STEP='$2'; $(cat scripts/rts-capture-tick.js)" 2>&1
}
for tick in $(seq "$from" 64 "$to"); do
  expected=$((expected+1))
  call_tick $tick open >> "$out/capture-$part.out"
  ready=0
  for _ in $(seq 1 75); do
    if call_tick $tick ready | grep -q "READY true"; then ready=1; break; fi
    sleep 2
  done
  [ "$ready" = 1 ] || { echo NOT_READY $tick >> "$out/capture-$part.out"; break; }
  if call_tick $tick shot >> "$out/capture-$part.out" && [ -s "$out/lane-$lane/$(printf 'tick-%04d' $tick).png" ]; then
    captured=$((captured+1))
  else
    echo NO_CAPTURE $tick >> "$out/capture-$part.out"
    break
  fi
done
echo CAPTURED $captured of $expected
[ "$captured" = "$expected" ] || { echo LANE_FAILED $part; kill $serve $chrome 2>/dev/null; exit 5; }
kill $serve 2>/dev/null
kill $chrome 2>/dev/null
echo LANE_END $part $(date +%H:%M:%S)
echo RTS_LANE_DONE $part
