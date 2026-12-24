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
/usr/lib/chromium/chromium.real $([ -n "${DISPLAY:-}" ] || echo --headless=new) --no-sandbox --remote-debugging-port=$chrome_port --user-data-dir="$out/profile" about:blank > "$out/chrome.out" 2>&1 &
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
reconnect=${BRIDGE_RECONNECT:-}
observe=${BRIDGE_OBSERVE:-}
reconnected=0
observed=0
stalled=0
last_progress=
for _ in $(seq 1 $deadline); do
  if [ -n "$observe" ] && [ "$observed" = 0 ]; then
    ht=$(playwriter -s "$sess" -e "const v = await state.host.evaluate(() => window.__bridge ? window.__bridge.tick : 0); console.log('HOSTTICK ' + v);" 2>&1 | grep -o "HOSTTICK [0-9]*" | cut -d' ' -f2)
    if [ -n "$ht" ] && [ "$ht" -ge "$observe" ]; then
      echo "OBSERVER_AT_HOST_TICK $ht" >> "$out/witness.out"
      open_role c2 "role=client&player=0"
      observed=1
    fi
  fi
  if [ -n "$reconnect" ] && [ "$reconnected" = 0 ]; then
    ht=$(playwriter -s "$sess" -e "const v = await state.host.evaluate(() => window.__bridge ? window.__bridge.tick : 0); console.log('HOSTTICK ' + v);" 2>&1 | grep -o "HOSTTICK [0-9]*" | cut -d' ' -f2)
    if [ -n "$ht" ] && [ "$ht" -ge "$reconnect" ]; then
      playwriter -s "$sess" -e "console.log('OLD ' + JSON.stringify(await state.c1.evaluate(() => window.__bridge ?? null)));" 2>&1 | grep "^OLD \|OLD {" | sed 's/^.*OLD //' > "$out/c1old.json"
      playwriter -s "$sess" -e "await state.c1.close(); console.log('DROPPED');" 2>&1 | tail -1 >> "$out/witness.out"
      echo "DROP_AT_HOST_TICK $ht" >> "$out/witness.out"
      open_role c1 "role=client&player=1"
      reconnected=1
    fi
  fi
  h=$(read_side host); a=$(read_side c0); b=$(read_side c1)
  printf '%s\n%s\n%s\n' "$h" "$a" "$b" > "$out/last-poll.txt"
  if [ -n "$observe" ]; then d=$(read_side c2); printf '%s\n' "$d" >> "$out/last-poll.txt"; fi
  done_all=1
  for x in "$h" "$a" "$b"; do echo "$x" | grep -q '"done":true' || done_all=0; done
  if [ -n "$observe" ]; then echo "$d" | grep -q '"done":true' || done_all=0; fi
  progress=$(printf '%s%s%s%s' "$h" "$a" "$b" "$d" | grep -o '"framesIn":[0-9]*' | tr '\n' ' ')
  if [ "$progress" = "$last_progress" ]; then stalled=$((stalled+1)); else stalled=0; fi
  last_progress="$progress"
  if [ "$stalled" -ge 20 ]; then echo "STALLED at poll $_ progress $progress" >> "$out/witness.out"; break; fi
  if [ "$done_all" = 1 ] && { [ -z "$observe" ] || [ "$observed" = 1 ]; } && { [ -z "$reconnect" ] || [ "$reconnected" = 1 ]; }; then break; fi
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
const old = (() => { try { return JSON.parse(fs.readFileSync('$out/c1old.json', 'utf8')); } catch (e) { return null; } })();
fs.writeFileSync('$out/match-state.json', JSON.stringify({ host: parse('BRIDGE_host'), c0: parse('BRIDGE_c0'), c1: parse('BRIDGE_c1'), c2: lines.find((l) => l.includes('BRIDGE_c2')) ? parse('BRIDGE_c2') : null, c1old: old }, null, 1));
" 2>&1
node scripts/bridge-match-check.cjs "$out/match-state.json" $ticks $join > "$out/witness.out.summary" 2>&1
cat "$out/witness.out.summary"
kill $relay $serve $chrome 2>/dev/null
echo BRIDGE_MATCH_DONE
