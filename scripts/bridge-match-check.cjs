const fs = require('fs');
const s = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const TICKS = Number(process.argv[3] || 1280);
const JOIN = process.argv[4] ? Number(process.argv[4]) : null;
const { host, c0, c1 } = s;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
const clients = [['c0', c0], ['c1', c1]];
need(host && !host.parseError && !host.missing, 'host state unreadable');
for (const [name, c] of clients) need(c && !c.parseError && !c.missing, name + ' state unreadable');
if (host && !host.parseError && !host.missing && clients.every(([, c]) => c && !c.parseError && !c.missing)) {
  need(host.done, 'host not done');
  need(!host.error, 'host error ' + host.error);
  need(host.oracleRows === TICKS + 1, 'oracle rows ' + host.oracleRows);
  need(host.oracleMismatches === 0, 'host oracle mismatches ' + host.oracleMismatches);
  need(host.peers === 2, 'host peers ' + host.peers);
  need(host.viewsDiffer > 0, 'player views never differ');
  const hostPeers = host.peerDigests || [];
  need(hostPeers.length === 2 && hostPeers.some((p) => p.player === 0) && hostPeers.some((p) => p.player === 1), 'host did not record one peer per player: ' + JSON.stringify(hostPeers.map((p) => p.player)));
  for (const [name, c] of clients) {
    need(c.done, name + ' not done');
    need(!c.error, name + ' error ' + c.error);
    need(c.oracleMismatches === 0, name + ' oracle mismatches ' + c.oracleMismatches);
    need(c.hashMismatches === 0, name + ' hash mismatches ' + c.hashMismatches);
    need(c.viewMismatches === 0, name + ' view mismatches ' + c.viewMismatches);
    need(c.clientTick === TICKS, name + ' ticks ' + c.clientTick);
    need(c.lastHash === undefined || c.lastHash === host.lastHash, name + ' last hash');
    need(c.clientLastHash === host.lastHash, name + ' last hash ' + c.clientLastHash + ' vs host ' + host.lastHash);
    const peer = hostPeers.find((p) => p.player === c.player);
    need(peer !== undefined, name + ' has no host peer for player ' + c.player);
    if (peer) {
      need(peer.digest === c.clientViewDigest, name + ' view digest host ' + peer.digest + ' client ' + c.clientViewDigest);
      need(peer.count === c.clientViewCount, name + ' view count host ' + peer.count + ' client ' + c.clientViewCount);
    }
    need(c.clientFulls >= 1, name + ' received no full STATE');
    if (JOIN === null) need(c.clientViewCount === TICKS, name + ' view count ' + c.clientViewCount);
  }
  need(c0.player === 0 && c1.player === 1, 'client players ' + c0.player + ',' + c1.player);
}
console.log('MATCH', reasons.length ? 'FAIL' : 'PASS');
for (const r of reasons) console.log('REASON', r);
if (host && !host.missing && !host.parseError) console.log('HOST digests', JSON.stringify(host.peerDigests || []).slice(0, 300), 'views differ on', host.viewsDiffer);
for (const [name, c] of clients) if (c && !c.missing && !c.parseError) console.log(name, 'player', c.player, 'ticks', c.clientTick, 'digest', c.clientViewDigest, 'count', c.clientViewCount, 'fulls', c.clientFulls);
