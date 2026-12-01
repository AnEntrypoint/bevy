const fs = require('fs');
const s = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const TICKS = Number(process.argv[3] || 1280);
const { host } = s;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
const readable = (x) => x && !x.parseError && !x.missing;
need(readable(host), 'host state unreadable');
const live = [['c0', s.c0], ['c1', s.c1]];
if (s.c2) live.push(['c2', s.c2]);
for (const [name, c] of live) need(readable(c), name + ' state unreadable');
if (readable(host)) {
  need(host.done, 'host not done');
  need(!host.error, 'host error ' + host.error);
  need(host.oracleRows === TICKS + 1, 'oracle rows ' + host.oracleRows);
  need(host.oracleMismatches === 0, 'host oracle mismatches ' + host.oracleMismatches);
  need(host.viewsDiffer > 0, 'player views never differ');
  const records = host.peerDigests || [];
  const matches = (c, dropped) => records.find((r) => r.player === c.player && r.count === c.clientViewCount && r.digest === c.clientViewDigest && !!r.dropped === dropped);
  for (const [name, c] of live) {
    if (!readable(c)) continue;
    need(c.done, name + ' not done');
    need(!c.error, name + ' error ' + c.error);
    need(c.oracleMismatches === 0, name + ' oracle mismatches ' + c.oracleMismatches);
    need(c.hashMismatches === 0, name + ' hash mismatches ' + c.hashMismatches);
    need(c.viewMismatches === 0, name + ' view mismatches ' + c.viewMismatches);
    need(c.clientTick === TICKS, name + ' ticks ' + c.clientTick);
    need(c.clientLastHash === host.lastHash, name + ' last hash ' + c.clientLastHash + ' vs host ' + host.lastHash);
    need(c.clientFulls >= 1, name + ' received no full STATE');
    need(matches(c, false) !== undefined, name + ' view digest/count not matched by any live host peer record for player ' + c.player);
  }
  if (readable(s.c1old)) {
    const old = s.c1old;
    // The host learns of a drop only when the peer's data channel closes, so its drop count can be past the client's last view; the dropped client's own views are verified per tick against its simulation instead.
    need(old.oracleMismatches === 0 && old.hashMismatches === 0 && old.viewMismatches === 0, 'dropped client mismatch');
    const drop = records.find((r) => r.dropped && r.player === old.player);
    need(drop !== undefined, 'no host drop record for player ' + old.player);
    if (drop) need(old.clientViewCount <= drop.count, 'dropped client saw ' + old.clientViewCount + ' views, host sent ' + drop.count + ' before detecting the drop');
    need(old.clientViewCount >= 1 && old.clientFulls >= 1, 'dropped client received no views');
    need(old.clientTick > 0, 'dropped client processed no ticks');
  }
  if (s.c1old) need(records.some((r) => r.dropped), 'host recorded no dropped peer');
}
const rateTicks = TICKS / 16;
for (const r of (host && host.peerDigests) || []) console.log('BYTES player', r.player, r.dropped ? 'dropped' : 'live', 'count', r.count, 'bytes', r.bytes, 'bytes/s at 16 Hz', r.bytes !== undefined ? Math.round(r.bytes / Math.max(r.count, 1) * 16) : 'n/a', 'rate ticks', rateTicks);
console.log('MATCH', reasons.length ? 'FAIL' : 'PASS');
for (const r of reasons) console.log('REASON', r);
if (readable(host)) console.log('HOST records', JSON.stringify(host.peerDigests || []).slice(0, 500));
for (const [name, c] of live) if (readable(c)) console.log(name, 'player', c.player, 'ticks', c.clientTick, 'count', c.clientViewCount, 'digest', c.clientViewDigest, 'fulls', c.clientFulls);
if (s.c1old) console.log('c1old player', s.c1old.player, 'count', s.c1old.clientViewCount, 'digest', s.c1old.clientViewDigest);
