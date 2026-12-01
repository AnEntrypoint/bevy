#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/bridge-match}
ticks=${BRIDGE_TICKS:-1280}
pace=${BRIDGE_PACE:-0}
join=${BRIDGE_JOIN:-}
deadline=${BRIDGE_DEADLINE:-600}
relay_port=${BRIDGE_RELAY_PORT:-8120}
page_port=${BRIDGE_PAGE_PORT:-8121}
chrome_port=${BRIDGE_CHROME_PORT:-9340}
mkdir -p "$out"
rm -f "$out/witness.out" "$out/match-state.json"
node scripts/nostr-relay.cjs $relay_port > "$out/relay.out" 2>&1 &
relay=$!
PORT=$page_port python3 scripts/serve-wasm.py > "$out/serve.out" 2>&1 &
serve=$!
/usr/lib/chromium/chromium.real --headless=new --no-sandbox --remote-debugging-port=$chrome_port --user-data-dir="$out/profile" about:blank > "$out/chrome.out" 2>&1 &
chrome=$!
for _ in $(seq 1 60); do curl -sf -o /dev/null http://127.0.0.1:$page_port/web/bridge/index.html && curl -sf -o /dev/null http://127.0.0.1:$chrome_port/json/version && break; sleep 1; done
ws=$(curl -s http://127.0.0.1:$chrome_port/json/version | node -e "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.parse(s).webSocketDebuggerUrl))")
sess=$(playwriter session new --direct "$ws" 2>&1 | sed -n 's/.*Session \([0-9]*\) created.*/\1/p')
echo SESSION $sess >> "$out/witness.out"
base="http://127.0.0.1:$page_port/web/bridge/index.html?relay=ws://127.0.0.1:$relay_port&room=match-$(date +%s%N)&ticks=$ticks&pace=$pace"
open_role() {
  playwriter -s "$sess" -e "state.logs = state.logs || {}; const p = await context.newPage(); state.$1 = p; state.logs.$1 = []; p.on('console', (m) => state.logs.$1.push('console ' + m.type() + ' ' + m.text())); p.on('pageerror', (e) => state.logs.$1.push('pageerror ' + e.message)); await p.goto('$base&$2', {waitUntil:'commit', timeout: 8000}); console.log('OPENED $1');" 2>&1 | tail -1 >> "$out/witness.out"
}
open_role host "role=host"
if [ -z "$join" ]; then
  open_role c0 "role=client&player=0"
  open_role c1 "role=client&player=1"
else
  for _ in $(seq 1 900); do
    t=$(playwriter -s "$sess" -e "const v = await state.host.evaluate(() => window.__bridge ? window.__bridge.tick : 0); console.log('HOSTTICK ' + v);" 2>&1 | grep -o "HOSTTICK [0-9]*" | cut -d' ' -f2)
    [ -n "$t" ] && [ "$t" -ge "$join" ] && break
    sleep 1
  done
  echo "JOIN_AT_HOST_TICK $t" >> "$out/witness.out"
  open_role c0 "role=client&player=0"
  open_role c1 "role=client&player=1"
fi
read_side() {
  playwriter -s "$sess" -e "const v = await state.$1.evaluate(() => JSON.stringify(window.__bridge ?? null)).catch((e) => 'EVAL_ERROR ' + e.message); console.log('BRIDGE_$1 ' + v);" 2>&1
}
for _ in $(seq 1 $deadline); do
  h=$(read_side host); a=$(read_side c0); b=$(read_side c1)
  printf '%s\n%s\n%s\n' "$h" "$a" "$b" > "$out/last-poll.txt"
  if echo "$h" | grep -q '"done":true' && echo "$a" | grep -q '"done":true' && echo "$b" | grep -q '"done":true'; then break; fi
  sleep 2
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
fs.writeFileSync('$out/match-state.json', JSON.stringify({ host: parse('BRIDGE_host'), c0: parse('BRIDGE_c0'), c1: parse('BRIDGE_c1') }, null, 1));
" 2>&1
node scripts/bridge-match-check.cjs "$out/match-state.json" $ticks $join > "$out/witness.out.summary" 2>&1
cat "$out/witness.out.summary"
kill $relay $serve $chrome 2>/dev/null
echo BRIDGE_MATCH_DONE
