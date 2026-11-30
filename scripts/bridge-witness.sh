#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/bridge}
ticks=${BRIDGE_TICKS:-5}
relay_port=8120
page_port=8121
chrome_port=9340
mkdir -p "$out"
rm -f "$out/witness.out"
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
page_url="http://127.0.0.1:$page_port/web/bridge/index.html?relay=ws://127.0.0.1:$relay_port&room=witness-$(date +%s)&ticks=$ticks"
playwriter -s "$sess" -e "state.host = await context.newPage(); await state.host.goto('${page_url}&role=host', {waitUntil:'commit', timeout: 8000}); state.client = await context.newPage(); await state.client.goto('${page_url}&role=client', {waitUntil:'commit', timeout: 8000}); console.log('PAGES_OPENED');" 2>&1 | tail -2 >> "$out/witness.out"
for _ in $(seq 1 60); do
  r=$(playwriter -s "$sess" -e "const h = await state.host.evaluate(() => window.__bridge && window.__bridge.done); const c = await state.client.evaluate(() => window.__bridge && window.__bridge.done); console.log('DONE', h, c);" 2>&1 | grep -o "DONE [a-z]* [a-z]*")
  [ "$r" = "DONE true true" ] && break
  sleep 2
done
playwriter -s "$sess" -e "const h = await state.host.evaluate(() => window.__bridge); const c = await state.client.evaluate(() => window.__bridge); console.log('STATE ' + JSON.stringify({host: h, client: c}));" 2>&1 | grep "STATE " | sed 's/.*STATE //' > "$out/state.json"
node -e "
const s = JSON.parse(require('fs').readFileSync('$out/state.json', 'utf8'));
const hashes = (side, want) => side.received.filter((f) => f.kind === 3).map((f) => f.tick + ':' + f.payload).sort();
const own = (side) => side.sent.map((f) => f.tick + ':' + f.hash.toString(16)).sort();
const ok = (me, peer) => JSON.stringify(hashes(peer)) === JSON.stringify(own(me)) && !me.error && !peer.error;
const pass = ok(s.host, s.client) && ok(s.client, s.host) && s.host.peers >= 1 && s.client.peers >= 1;
console.log('WITNESS', pass ? 'PASS' : 'FAIL', 'host peers', s.host.peers, 'client peers', s.client.peers, 'host got', hashes(s.host).length, 'client got', hashes(s.client).length);
const hello = (side) => side.received.filter((f) => f.kind === 1).map((f) => f.payload);
console.log('HELLO host got', JSON.stringify(hello(s.host)), 'client got', JSON.stringify(hello(s.client)));
" >> "$out/witness.out" 2>&1
cat "$out/witness.out"
kill $relay $serve $chrome 2>/dev/null
echo BRIDGE_WITNESS_DONE
