const fs = require('fs');
const s = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const TICKS = Number(process.argv[3] || 1280);
const N = Number(process.argv[4] || 2);
const { host, clients } = s;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
const readable = (x) => x && !x.parseError && !x.missing;
need(readable(host), 'host state unreadable');
if (readable(host)) {
  need(host.live === true, 'host did not run the live duel');
  need(host.done, 'host not done');
  need(!host.error, 'host error ' + host.error);
  need(host.tick === TICKS, 'host stopped at tick ' + host.tick);
  need((host.applied || 0) > 0, 'host applied no live orders');
  need((host.refusedOwner || 0) >= 1, 'host refused no order for a unit it does not own');
}
const summary = [];
clients.forEach((c, i) => {
  if (!readable(c)) { need(false, 'client ' + i + ' unreadable'); return; }
  need(c.done, 'client ' + i + ' not done (tick ' + c.clientTick + ')');
  need(!c.error, 'client ' + i + ' error ' + c.error);
  need(c.clientTick === TICKS, 'client ' + i + ' stopped at tick ' + c.clientTick);
  need(c.hashMismatches === 0, 'client ' + i + ' hash mismatches ' + c.hashMismatches);
  need(c.clientLastHash === host.lastHash, 'client ' + i + ' final hash ' + c.clientLastHash + ' vs host ' + host.lastHash);
  need((c.clientApplied || 0) === host.applied, 'client ' + i + ' applied ' + c.clientApplied + ' of the host\'s ' + host.applied + ' accepted orders');
  need((c.clientRefused || 0) === host.refusedSim, 'client ' + i + ' refused ' + (c.clientRefused || 0) + ' attempts, host refused ' + host.refusedSim);
  need(c.firstMismatch === undefined, 'client ' + i + ' first hash mismatch at tick ' + c.firstMismatch);
  need((c.ordersSent || 0) >= 1, 'client ' + i + ' sent no orders');
  summary.push({ i, player: c.player, sent: c.ordersSent, enemy: c.enemyOrdersSent || 0, applied: c.clientApplied });
});
console.log(reasons.length ? 'LIVE FAIL' : 'LIVE PASS', 'clients', N, 'ticks', TICKS, 'host applied', host && host.applied, 'refused owner', host && host.refusedOwner, 'refused sim', host && host.refusedSim);
for (const r of reasons) console.log('REASON', r);
console.log('HOST_LAST_HASH', host && host.lastHash, 'HOST_TICK_MS mean', host && host.tickMsTotal ? (host.tickMsTotal / TICKS).toFixed(3) : 'n/a');
console.log('CLIENTS', JSON.stringify(summary));
