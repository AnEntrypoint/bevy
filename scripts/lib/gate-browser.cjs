'use strict';
const fs = require('fs');
const http = require('http');
const path = require('path');

const FORBIDDEN = /google|chrome$/i;

const browserOf = (gate) => {
  const pid = fs.readlinkSync(path.join(gate, 'chrome-profile', 'SingletonLock')).split('-').pop();
  const program = fs.readlinkSync('/proc/' + pid + '/exe');
  if (FORBIDDEN.test(program)) throw new Error('the gate browser is ' + program + ', not Chromium');
  const port = Number(fs.readFileSync(path.join(gate, '.playwriter', 'port'), 'utf8'));
  if (!port) throw new Error('the gate at ' + gate + ' has no port');
  return { pid: Number(pid), program, port, address: 'http://127.0.0.1:' + port };
};

const leaseOf = (port) => new Promise((resolve, reject) => {
  const asked = http.get({ host: '127.0.0.1', port, path: '/__pwp/lease', headers: { 'X-Pwp-Pid': String(process.pid) } }, (answer) => {
    answer.on('error', () => null);
    answer.once('data', () => resolve(() => asked.destroy()));
  });
  asked.on('error', reject);
});

const connectTo = async (chromium, gate) => {
  const found = browserOf(gate);
  await leaseOf(found.port);
  return chromium.connectOverCDP(found.address);
};

module.exports = { browserOf, connectTo };
