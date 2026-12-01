const fs = require('fs');
const report = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const { host, client } = report;
const TICKS = Number(process.argv[3] || 1280);
const JOIN = process.argv[4] ? Number(process.argv[4]) : null;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
need(host && !host.parseError, 'host state unreadable');
need(client && !client.parseError, 'client state unreadable');
if (host && client && !host.parseError && !client.parseError) {
  const lastTick = JOIN === null ? TICKS : TICKS;
  need(host.done, 'host not done');
  need(client.done, 'client not done');
  need(!host.error && !client.error, 'error host=' + host.error + ' client=' + client.error);
  need(host.peers === 1 && client.peers === 1, 'peers host ' + host.peers + ' client ' + client.peers);
  need(host.oracleRows === TICKS + 1, 'oracle table rows ' + host.oracleRows);
  need(host.oracleMismatches === 0, 'host oracle mismatches ' + host.oracleMismatches + ' first ' + host.oracleFirst);
  need(client.oracleMismatches === 0, 'client oracle mismatches ' + client.oracleMismatches + ' first ' + client.oracleFirst);
  need(host.tick === TICKS, 'host ticks ' + host.tick);
  need(client.clientTick === lastTick, 'client ticks ' + client.clientTick);
  need(client.hashMismatches === 0, 'client hash mismatches ' + client.hashMismatches);
  need(host.lastHash === client.clientLastHash, 'last hash host ' + host.lastHash + ' client ' + client.clientLastHash);
  need(host.viewsDiffer > 0, 'player views never differ: fog is not per player');
  need(client.viewMismatches === 0, 'client view differs from its own sim view: ' + client.viewMismatches);
  need(host.viewCount === client.clientViewCount, 'view counts host ' + host.viewCount + ' client ' + client.clientViewCount);
  need(host.viewDigest !== null && host.viewDigest === client.clientViewDigest, 'player view digests host ' + host.viewDigest + ' client ' + client.clientViewDigest);
  need(client.clientFulls >= 1, 'client received no full STATE');
  if (JOIN === null) {
    need(host.viewCount === TICKS, 'view count ' + host.viewCount);
    need(host.fullFrames === Math.ceil(TICKS / 20), 'full frames ' + host.fullFrames);
  } else {
    need(host.viewCount === TICKS - JOIN + 1, 'late join view count ' + host.viewCount + ' expected ' + (TICKS - JOIN + 1));
    need(client.clientFulls === 1 + Math.floor((TICKS - JOIN) / 20), 'late join full STATE frames ' + client.clientFulls);
  }
}
console.log('WITNESS', reasons.length ? 'FAIL' : 'PASS');
for (const r of reasons) console.log('REASON', r);
if (host && client && !host.parseError && !client.parseError) {
  console.log('TWO_PLAYER host views differ on', host.viewsDiffer, 'ticks; host p1 digest', host.viewDigest, 'client digest', client.clientViewDigest, 'counts', host.viewCount, client.clientViewCount);
  console.log('TICKS host', host.tick, 'client', client.clientTick, 'oracle rows', host.oracleRows, 'joins', host.joins);
  console.log('FOG host full', host.fullFrames, 'delta', host.deltaFrames, 'client fulls', client.clientFulls, 'view mismatches', client.viewMismatches);
}
