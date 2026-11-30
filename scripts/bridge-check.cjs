const fs = require('fs');
const report = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const { host, client } = report;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
const hashSet = (side) => [...new Set(side.received.filter((f) => f.kind === 3).map((f) => f.tick + ':' + f.hash))].sort();
const ownSet = (side) => [...new Set(side.sent.map((f) => f.tick + ':' + f.hash))].sort();
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
for (const [name, side] of [['host', host], ['client', client]]) {
  need(side && !side.parseError, name + ' state unreadable');
  if (!side || side.parseError) continue;
  need(side.done, name + ' not done');
  need(!side.error, name + ' error ' + side.error);
  need(side.peerKeys.length === 1, name + ' peers ' + side.peerKeys.length);
}
if (host && client && !host.parseError && !client.parseError) {
  need(same(hashSet(host), ownSet(client)), 'host received hashes differ from client sent');
  need(same(hashSet(client), ownSet(host)), 'client received hashes differ from host sent');
  need(client.mismatches.length === 0, 'client lockstep mismatches ' + JSON.stringify(client.mismatches));
  need(host.seed !== null && host.seed === client.seed, 'seed not agreed: host ' + host.seed + ' client ' + client.seed);
  need(host.handshakePeerRole === 1, 'host did not receive a client hello');
  need(same(host.ordersAt['3'], client.ordersAt['3']), 'orders at tick 3 differ');
  need(host.ordersAt['3'] && host.ordersAt['3'].length === 1 && host.ordersAt['3'][0].player === 1, 'client order not applied by host');
}
if (host && client && !host.parseError && !client.parseError) {
  const ticks = host.sent.length;
  const hv = host.viewHashes || {};
  const cv = client.viewHashes || {};
  const bad = [];
  for (let t = 1; t <= ticks; t += 1) {
    if (hv[t] === undefined || hv[t] !== cv[t]) bad.push(t);
    if (JSON.stringify(host.viewIds[t]) !== JSON.stringify(client.viewIds[t])) bad.push('ids' + t);
  }
  need(bad.length === 0, 'client view differs from host view at ticks ' + bad.slice(0, 10).join(','));
  const fulls = client.received.filter((f) => f.kind === 4).length;
  const deltas = client.received.filter((f) => f.kind === 5).length;
  need(fulls === Math.ceil(ticks / 20), 'full STATE frames ' + fulls + ' expected ' + Math.ceil(ticks / 20));
  need(fulls + deltas === ticks, 'snapshot frames ' + (fulls + deltas) + ' expected ' + ticks);
  console.log('SNAPSHOTS full', fulls, 'delta', deltas, 'view ticks checked', ticks);
}
console.log('WITNESS', reasons.length ? 'FAIL' : 'PASS');
for (const r of reasons) console.log('REASON', r);
if (host && client && !host.parseError && !client.parseError) {
  console.log('SEED', host.seed, client.seed, 'ORDERS_AT_3 host', JSON.stringify(host.ordersAt['3']), 'client', JSON.stringify(client.ordersAt['3']));
  console.log('HASHES host', JSON.stringify(ownSet(host)).slice(0, 300));
}
