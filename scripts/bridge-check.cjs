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
console.log('WITNESS', reasons.length ? 'FAIL' : 'PASS');
for (const r of reasons) console.log('REASON', r);
if (host && client && !host.parseError && !client.parseError) {
  console.log('SEED', host.seed, client.seed, 'ORDERS_AT_3 host', JSON.stringify(host.ordersAt['3']), 'client', JSON.stringify(client.ordersAt['3']));
  console.log('HASHES host', JSON.stringify(ownSet(host)).slice(0, 300));
}
