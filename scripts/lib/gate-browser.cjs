'use strict';
const fs = require('fs');
const path = require('path');

const FORBIDDEN = /google|chrome$/i;

const browserOf = (gate) => {
  const pid = fs.readlinkSync(path.join(gate, 'chrome-profile', 'SingletonLock')).split('-').pop();
  const program = fs.readlinkSync('/proc/' + pid + '/exe');
  if (FORBIDDEN.test(program)) throw new Error('the gate browser is ' + program + ', not Chromium');
  const flag = fs.readFileSync('/proc/' + pid + '/cmdline', 'utf8').split('\0').find((word) => word.startsWith('--remote-debugging-port='));
  if (!flag) throw new Error('the gate browser ' + pid + ' has no debugging port');
  return { pid: Number(pid), program, address: 'http://127.0.0.1:' + flag.split('=')[1] };
};

module.exports = { browserOf };
