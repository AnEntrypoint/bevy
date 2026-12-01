const fs = require('fs');
const report = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const { host, client } = report;
const reasons = [];
const need = (ok, why) => { if (!ok) reasons.push(why); };
const TICKS = Number(process.argv[3] || 1280);
need(host && !host.parseError, 'host state unreadable');
need(client && !client.parseError, 'client state unreadable');
if (host && client && !host.parseError && !client.parseError) {
  need(host.done && client.done, 'not both done: host ' + host.done + ' client ' + client.done);
  need(!host.error && !client.error, 'error host=' + host.error + ' client=' + client.error);
  need(host.peers === 1 && client.peers === 1, 'peers host ' + host.peers + ' client ' + client.peers);
  need(host.oracleRows === TICKS + 1, 'oracle table rows ' + host.oracleRows);
  need(host.oracleMismatches === 0, 'host oracle mismatches ' + host.oracleMismatches + ' first ' + host.oracleFirst);
  need(client.oracleMismatches === 0, 'client oracle mismatches ' + client.oracleMismatches + ' first ' + client.oracleFirst);
  need(host.tick === TICKS, 'host ticks ' + host.tick);
  need(client.clientTick === TICKS, 'client ticks ' + client.clientTick);
  need(client.hashMismatches === 0, 'client hash mismatches ' + client.hashMismatches);
  need(client.viewMismatches === 0, 'client fog view mismatches ' + client.viewMismatches);
  need(host.digest !== null && host.digest === host.digest, 'host digest missing');
  need(host.lastHash === client.clientLastHash, 'last hash host ' + host.lastHash + ' client ' + client.clientLastHash);
  need(host.hostViewHash !== undefined && host.hostViewHash.length > 0, 'no fog view');
  need(host.fullFrames === Math.ceil(TICKS / 20), 'full frames ' + host.fullFrames);
  need(host.deltaFrames === TICKS - Math.ceil(TICKS / 20), 'delta frames ' + host.deltaFrames);
}
console.log('WITNESS', reasons.length ? 'FAIL' : 'PASS');
for (const r of reasons) console.log('REASON', r);
if (host && client && !host.parseError && !client.parseError) {
  console.log('TICKS host', host.tick, 'client', client.clientTick, 'oracle rows', host.oracleRows);
  console.log('HASH host digest', host.digest, 'last', host.lastHash, 'client last', client.clientLastHash);
  console.log('FOG frames full', host.fullFrames, 'delta', host.deltaFrames, 'view mismatches', client.viewMismatches);
}
