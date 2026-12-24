#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/bridge}
ticks=${BRIDGE_TICKS:-1280}
deadline=${BRIDGE_DEADLINE:-300}
relay_port=8120
page_port=8121
chrome_port=9340
mkdir -p "$out"
rm -f "$out/witness.out" "$out/state-"*.json "$out/console-"*.txt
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
page_url="http://127.0.0.1:$page_port/web/bridge/index.html?relay=ws://127.0.0.1:$relay_port&room=witness-$(date +%s%N)&ticks=$ticks"
open_role() {
  role=$1
  playwriter -s "$sess" -e "state.logs = state.logs || {host: [], client: []}; const p = await context.newPage(); state.$role = p; p.on('console', (m) => state.logs.$role.push('console ' + m.type() + ' ' + m.text())); p.on('pageerror', (e) => state.logs.$role.push('pageerror ' + e.message)); await p.goto('${page_url}&role=$role&pace=${pace}', {waitUntil:'commit', timeout: 8000}); console.log('OPENED $role');" 2>&1 | tail -1 >> "$out/witness.out"
}
pace=${BRIDGE_PACE:-0}
join=${BRIDGE_JOIN:-}
if [ -z "$join" ]; then
  open_role host
  open_role client
else
  open_role host
  for _ in $(seq 1 600); do
    t=$(playwriter -s "$sess" -e "const v = await state.host.evaluate(() => window.__bridge ? window.__bridge.tick : 0); console.log('HOSTTICK ' + v);" 2>&1 | grep -o "HOSTTICK [0-9]*" | cut -d' ' -f2)
    [ -n "$t" ] && [ "$t" -ge "$join" ] && break
    sleep 1
  done
  echo "JOIN_AT_HOST_TICK $t" >> "$out/witness.out"
  open_role client
fi
read_side() {
  playwriter -s "$sess" -e "const v = await state.$1.evaluate(() => JSON.stringify(window.__bridge ?? null, (k, x) => (typeof x === 'bigint' ? x.toString(16) : x))).catch((e) => 'EVAL_ERROR ' + e.message); console.log('BRIDGE_$1 ' + v);" 2>&1
}
for _ in $(seq 1 $deadline); do
  h=$(read_side host); c=$(read_side client)
  printf '%s\n%s\n' "$h" "$c" > "$out/last-poll.txt"
  if echo "$h$c" | grep -q '"done":true' && echo "$h" | grep -q '"done":true' && echo "$c" | grep -q '"done":true'; then break; fi
  sleep 2
done
playwriter -s "$sess" -e "console.log('LOGS ' + JSON.stringify(state.logs));" > "$out/console-raw.txt" 2>&1
cp "$out/last-poll.txt" "$out/witness.out.polls"
node scripts/bridge-state.cjs "$out" > "$out/state.out" 2>&1
node scripts/bridge-duel-check.cjs "$out/state.json" $ticks $join > "$out/witness.out.summary" 2>&1
cat "$out/witness.out" "$out/witness.out.summary"
echo LAST_POLL; cat "$out/last-poll.txt" | cut -c1-600
kill $relay $serve $chrome 2>/dev/null
echo BRIDGE_WITNESS_DONE
