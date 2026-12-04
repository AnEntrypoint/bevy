const fs = require('fs');
const s = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
console.log('META', JSON.stringify(s.meta || null));
const TICKS = Number(process.argv[3] || 1280);
const N = Number(process.argv[4] || 10);
const { host, clients } = s;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
const readable = (x) => x && !x.parseError && !x.missing;
need(readable(host), 'host state unreadable');
if (readable(host)) {
  need(host.done, 'host not done');
  need(!host.error, 'host error ' + host.error);
  need(host.oracleMismatches === 0, 'host oracle mismatches ' + host.oracleMismatches);
  need(host.viewsDiffer > 0, 'player views never differ');
  need(host.oracleRows === TICKS + 1, 'oracle rows ' + host.oracleRows);
}
const records = (readable(host) && host.peerDigests) || [];
const seconds = TICKS / 16;
const rows = [];
clients.forEach((c, i) => {
  if (!readable(c)) { need(false, 'client ' + i + ' unreadable'); return; }
  need(c.done, 'client ' + i + ' not done (ticks ' + c.clientTick + ')');
  need(!c.error, 'client ' + i + ' error ' + c.error);
  need(c.oracleMismatches === 0 && c.hashMismatches === 0 && c.viewMismatches === 0, 'client ' + i + ' mismatches oracle ' + c.oracleMismatches + ' hash ' + c.hashMismatches + ' view ' + c.viewMismatches);
  need(c.clientTick === TICKS, 'client ' + i + ' ticks ' + c.clientTick);
  const rec = records.find((r) => r.player === c.player && r.count === c.clientViewCount && r.digest === c.clientViewDigest);
  need(rec !== undefined, 'client ' + i + ' view digest not matched by a host record for player ' + c.player);
  rows.push({ i, player: c.player, count: c.clientViewCount });
});
need(records.filter((r) => !r.dropped).length >= N, 'host recorded ' + records.length + ' peers for ' + N + ' clients');
const bytesPerSec = records.filter((r) => !r.dropped && r.bytes !== undefined).map((r) => Math.round(r.bytes / Math.max(r.count, 1) * 16));
const BYTES_BUDGET = Number(process.env.BYTES_BUDGET || 1510);
const MEAN_TICK_BUDGET_MS = Number(process.env.MEAN_TICK_MS || 10);
const MAX_TICK_BUDGET_MS = Number(process.env.MAX_TICK_MS || 62.5);
const meanTick = readable(host) && host.tickMsTotal !== undefined ? host.tickMsTotal / TICKS : null;
const maxTick = readable(host) ? host.tickMsMax : null;
need(bytesPerSec.length > 0 && Math.max(...bytesPerSec) <= BYTES_BUDGET, 'bytes per client per second over budget ' + BYTES_BUDGET);
need(meanTick !== null && meanTick <= MEAN_TICK_BUDGET_MS, 'mean host tick over budget ' + MEAN_TICK_BUDGET_MS + ' ms');
const hist = readable(host) && host.tickHist ? host.tickHist : null;
const histTotal = hist ? hist.reduce((a, b) => a + b, 0) : 0;
let p99 = null;
if (hist && histTotal > 0) { let acc = 0; for (let b = 0; b < hist.length; b++) { acc += hist[b]; if (acc >= 0.99 * histTotal) { p99 = b + 1; break; } } }
need(p99 !== null, 'no tick histogram');
need(maxTick !== null && maxTick <= MAX_TICK_BUDGET_MS, 'max host tick over the 62.5 ms tick (' + MAX_TICK_BUDGET_MS + ' ms): the 16 Hz tick does not hold');
console.log(reasons.length ? 'FANOUT FAIL' : 'FANOUT PASS', 'clients', N, 'ticks', TICKS, 'budgets bytes/s', BYTES_BUDGET, 'mean ms', MEAN_TICK_BUDGET_MS, 'max ms', MAX_TICK_BUDGET_MS, '(p99 reported, not a budget)');
for (const r of reasons) console.log('REASON', r);
console.log('BYTES_PER_CLIENT_PER_SECOND min', Math.min(...bytesPerSec), 'max', Math.max(...bytesPerSec), 'list', JSON.stringify(bytesPerSec));
console.log('HOST_TICK_P99_MS_UPPER_BOUND', p99, 'ticks', histTotal, 'over budget', hist ? hist.slice(Math.floor(MAX_TICK_BUDGET_MS) + 1).reduce((a, b) => a + b, 0) : 'n/a');
console.log('HOST_TICK_MS mean', meanTick === null ? 'n/a' : meanTick.toFixed(3), 'max', maxTick === null ? 'n/a' : maxTick.toFixed(3));
console.log('SECONDS_OF_REPLAY', seconds, 'ROWS', JSON.stringify(rows.slice(0, 3)));
if (readable(host) && host.tickMsMaxDetail) console.log('HOST_TICK_MAX_DETAIL', JSON.stringify(host.tickMsMaxDetail));
