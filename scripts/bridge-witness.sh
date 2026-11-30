#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/bridge}
ticks=${BRIDGE_TICKS:-5}
deadline=${BRIDGE_DEADLINE:-60}
relay_port=8120
page_port=8121
chrome_port=9340
mkdir -p "$out"
rm -f "$out/witness.out" "$out/state-"*.json "$out/console-"*.txt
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
page_url="http://127.0.0.1:$page_port/web/bridge/index.html?relay=ws://127.0.0.1:$relay_port&room=witness-$(date +%s%N)&ticks=$ticks"
for role in host client; do
  playwriter -s "$sess" -e "state.logs = state.logs || {host: [], client: []}; const p = await context.newPage(); state.$role = p; p.on('console', (m) => state.logs.$role.push('console ' + m.type() + ' ' + m.text())); p.on('pageerror', (e) => state.logs.$role.push('pageerror ' + e.message)); await p.goto('${page_url}&role=$role', {waitUntil:'commit', timeout: 8000}); console.log('OPENED $role');" 2>&1 | tail -1 >> "$out/witness.out"
done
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
node -e "
const fs = require('fs');
const out = '$out';
const lines = fs.readFileSync(out + '/last-poll.txt', 'utf8').split('\n');
const raw = fs.readFileSync(out + '/console-raw.txt', 'utf8');
const parse = (line, tag) => {
  const i = line.indexOf(tag);
  if (i < 0) return null;
  const text = line.slice(i + tag.length).trim();
  try { return JSON.parse(text); } catch (e) { return { parseError: String(e.message), raw: text.slice(0, 300) }; }
};
const host = parse(lines.find((l) => l.includes('BRIDGE_host')) || '', 'BRIDGE_host ');
const client = parse(lines.find((l) => l.includes('BRIDGE_client')) || '', 'BRIDGE_client ');
const logs = (raw.match(/LOGS (.*)/) || [])[1];
const report = { host, client, logs: logs ? JSON.parse(logs.replace(/\[log\] /g, '')) : null };
fs.writeFileSync(out + '/state.json', JSON.stringify(report, null, 1));
const uniq = (list) => [...new Set(list)].sort();
const hashSet = (side) => uniq(side.received.filter((f) => f.kind === 3).map((f) => f.tick + ':' + f.payload));
const ownSet = (side) => uniq(side.sent.map((f) => f.tick + ':' + f.hash));
const ok = (me, peer) => me && peer && !me.parseError && !peer.parseError && me.done && peer.done && !me.error && !peer.error &&
  me.peerKeys && me.peerKeys.length === 1 && peer.peerKeys && peer.peerKeys.length === 1 &&
  peer.received.some((f) => f.kind === 1 && f.payload === peer.role) === false &&
  me.received.some((f) => f.kind === 1 && f.payload === peer.role) &&
  JSON.stringify(hashSet(me)) === JSON.stringify(ownSet(peer)) && hashSet(me).length === ownSet(peer).length;
const pass = ok(host, client) && ok(client, host);
const matches = (me, peer) => me && peer && JSON.stringify(hashSet(me)) === JSON.stringify(ownSet(peer));
console.log('TICKS_MATCH host<-client', matches(host, client), 'client<-host', matches(client, host), 'distinct peers', host && host.peerKeys && host.peerKeys.length, client && client.peerKeys && client.peerKeys.length);
console.log('WITNESS', pass ? 'PASS' : 'FAIL');
console.log('host', JSON.stringify(host && (host.parseError || { done: host.done, peers: host.peers, error: host.error, received: host.received && host.received.length })));
console.log('client', JSON.stringify(client && (client.parseError || { done: client.done, peers: client.peers, error: client.error, received: client.received && client.received.length })));
console.log('logs', String(report.logs).slice(0, 1500));
" > "$out/witness.out.summary" 2>&1
cat "$out/witness.out" "$out/witness.out.summary"
echo LAST_POLL; cat "$out/last-poll.txt" | cut -c1-600
kill $relay $serve $chrome 2>/dev/null
echo BRIDGE_WITNESS_DONE
