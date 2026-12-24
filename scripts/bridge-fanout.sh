#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/bridge-fanout}
n=${BRIDGE_CLIENTS:-10}
ticks=${BRIDGE_TICKS:-1280}
pace=${BRIDGE_PACE:-0}
deadline=${BRIDGE_DEADLINE:-900}
relay_port=${BRIDGE_RELAY_PORT:-8120}
page_port=${BRIDGE_PAGE_PORT:-8121}
chrome_port=${BRIDGE_CHROME_PORT:-9340}
host_chrome_port=${BRIDGE_HOST_CHROME_PORT:-9341}
mkdir -p "$out"
rm -f "$out/witness.out" "$out/fanout-state.json" "$out/last-poll.txt"
wasm_file=web/wasm-duel/bevy-duel-wasm_bg.wasm
want_inputs=$(bash scripts/duel-inputs-hash.sh)
have_inputs=$(cat web/wasm-duel/build-inputs.sha 2>/dev/null || echo none)
if [ "${BRIDGE_DRY:-0}" = 1 ]; then echo PLAN wasm=$wasm_file exists=$([ -f $wasm_file ] && echo yes || echo no) inputs_now=$want_inputs inputs_built=$have_inputs; fi
if [ ! -f "$wasm_file" ] || [ "$want_inputs" != "$have_inputs" ]; then
  if [ "${BRIDGE_REBUILD:-0}" = 1 ] && [ "${BRIDGE_DRY:-0}" != 1 ]; then
    RTS_OUT="$out/duel-build" bash scripts/rts-wasm-duel-build.sh > "$out/duel-build.out" 2>&1 || { echo "BRIDGE_REFUSED duel wasm rebuild failed, see $out/duel-build.out" > "$out/witness.out"; cat "$out/witness.out"; exit 3; }
  else
    echo "BRIDGE_REFUSED $wasm_file does not match the current sources and oracle (inputs built $have_inputs, now $want_inputs); rebuild with BRIDGE_REBUILD=1 or scripts/rts-wasm-duel-build.sh" | tee "$out/witness.out"
    if [ "${BRIDGE_DRY:-0}" = 1 ]; then echo PLAN_RESULT would_refuse; exit 0; fi
    exit 3
  fi
fi
if [ "${BRIDGE_DRY:-0}" = 1 ]; then echo PLAN_RESULT would_run; exit 0; fi
export META_TREE=$(git rev-parse --short HEAD) META_ORACLE=$(md5sum testdata/duel-routes/duel-routes.hashes | cut -d" " -f1) META_ORACLE_ROWS=$(wc -l < testdata/duel-routes/duel-routes.hashes) META_WASM=$(md5sum web/wasm-duel/bevy-duel-wasm_bg.wasm 2>/dev/null | cut -d" " -f1) META_WASM_TIME=$(date -r web/wasm-duel/bevy-duel-wasm_bg.wasm +%FT%T 2>/dev/null)
echo META tree $META_TREE oracle $META_ORACLE rows $META_ORACLE_ROWS wasm $META_WASM built $META_WASM_TIME > "$out/meta.txt"
node scripts/nostr-relay.cjs $relay_port > "$out/relay.out" 2>&1 &
relay=$!
PORT=$page_port python3 scripts/serve-wasm.py > "$out/serve.out" 2>&1 &
serve=$!
${CHROMIUM:-/data/cache/bin/chromium} $([ -n "${DISPLAY:-}" ] || echo --headless=new) --no-sandbox --remote-debugging-port=$chrome_port --user-data-dir="$out/profile" about:blank > "$out/chrome.out" 2>&1 &
chrome=$!
${CHROMIUM:-/data/cache/bin/chromium} $([ -n "${DISPLAY:-}" ] || echo --headless=new) --no-sandbox --remote-debugging-port=$host_chrome_port --user-data-dir="$out/profile-host" about:blank > "$out/chrome-host.out" 2>&1 &
chrome_host=$!
for _ in $(seq 1 60); do curl -sf -o /dev/null http://127.0.0.1:$page_port/web/bridge/index.html && curl -sf -o /dev/null http://127.0.0.1:$chrome_port/json/version && curl -sf -o /dev/null http://127.0.0.1:$host_chrome_port/json/version && break; sleep 1; done
ws=$(curl -s http://127.0.0.1:$chrome_port/json/version | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).webSocketDebuggerUrl))")
sess=$(playwriter session new --direct "$ws" 2>&1 | sed -n 's/.*Session \([0-9]*\) created.*/\1/p')
ws_host=$(curl -s http://127.0.0.1:$host_chrome_port/json/version | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).webSocketDebuggerUrl))")
sess_host=$(playwriter session new --direct "$ws_host" 2>&1 | sed -n 's/.*Session \([0-9]*\) created.*/\1/p')
echo SESSION $sess HOST_SESSION $sess_host >> "$out/witness.out"
live_q=""
seats=${BRIDGE_SEATS:-2}
scen=${BRIDGE_SCENARIO:-duel}
[ "${BRIDGE_LIVE:-}" = 1 ] && live_q="&live=1"
base="http://127.0.0.1:$page_port/web/bridge/index.html?relay=ws://127.0.0.1:$relay_port&room=fanout-$(date +%s%N)&ticks=$ticks&pace=$pace&seats=$seats&scenario=$scen$live_q"
session_for() { if [ "$1" = host ]; then echo "$sess_host"; else echo "$sess"; fi; }
open_page() {
  playwriter -s "$(session_for $1)" -e "state.logs = state.logs || {}; const p = await context.newPage(); state.$1 = p; await p.goto('$base&$2', {waitUntil:'commit', timeout: 8000}); console.log('OPENED $1');" 2>&1 | tail -1 >> "$out/witness.out"
}
open_page host "role=host&expect=$n"
for i in $(seq 0 $((n - 1))); do open_page f$i "role=client&player=$((i % seats))"; done
names="host"
for i in $(seq 0 $((n - 1))); do names="$names f$i"; done
read_side() {
  playwriter -s "$(session_for $1)" -e "const v = await state.$1.evaluate(() => JSON.stringify(window.__bridge ?? null)).catch((e) => 'EVAL_ERROR ' + e.message); console.log('BRIDGE_$1 ' + v);" 2>&1
}
last_progress=
last_change=$(date +%s)
for _ in $(seq 1 $deadline); do
  : > "$out/last-poll.txt"
  done_all=1
  for nm in $names; do
    r=$(read_side $nm)
    echo "$r" >> "$out/last-poll.txt"
    echo "$r" | grep -q '"done":true' || done_all=0
  done
  if [ "$done_all" = 1 ]; then break; fi
  progress=$(grep -o '"framesIn":[0-9]*\|"clientTick":[0-9]*' "$out/last-poll.txt" | tr '\n' ' ')
  if [ "$progress" != "$last_progress" ]; then last_progress="$progress"; last_change=$(date +%s); fi
  if [ $(( $(date +%s) - last_change )) -ge ${BRIDGE_STALL_S:-120} ]; then echo "STALLED $progress" >> "$out/witness.out"; break; fi
  sleep 3
done
node -e "
const fs = require('fs');
const lines = fs.readFileSync('$out/last-poll.txt', 'utf8').split('\n');
const parse = (tag) => {
  const line = lines.find((l) => l.includes(tag + ' ')) || '';
  const at = line.indexOf(tag + ' ');
  if (at < 0) return { missing: true };
  const text = line.slice(at + tag.length + 1).trim();
  try { return JSON.parse(text); } catch (e) { return { parseError: String(e.message), raw: text.slice(0, 200) }; }
};
const clients = [];
for (let i = 0; i < $n; i++) clients.push(parse('BRIDGE_f' + i));
fs.writeFileSync('$out/fanout-state.json', JSON.stringify({ meta: { tree: process.env.META_TREE, oracleMd5: process.env.META_ORACLE, oracleRows: Number(process.env.META_ORACLE_ROWS), wasmMd5: process.env.META_WASM, wasmBuilt: process.env.META_WASM_TIME }, host: parse('BRIDGE_host'), clients }, null, 1));
" 2>&1
if [ "${BRIDGE_LIVE:-}" = 1 ]; then node scripts/bridge-live-check.cjs "$out/fanout-state.json" $ticks $n > "$out/witness.out.summary" 2>&1; node scripts/bridge-live-replay.mjs "$out/fanout-state.json" >> "$out/witness.out.summary" 2>&1; else node scripts/bridge-fanout-check.cjs "$out/fanout-state.json" $ticks $n > "$out/witness.out.summary" 2>&1; fi
cat "$out/witness.out.summary"
kill $relay $serve $chrome 2>/dev/null
kill $chrome_host 2>/dev/null
echo BRIDGE_FANOUT_DONE
