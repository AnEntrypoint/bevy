#!/usr/bin/env node
'use strict';
const fs = require('fs');

const lines = fs.readFileSync(process.argv[2], 'utf8').split('\n').filter((l) => l.startsWith('SYSTRACE-WINDOW '));
const last = new Map();
for (const line of lines) {
  const [, name, ...rest] = line.split(' ');
  const body = rest.join(' ');
  if (body === 'none' || body === 'RESULT_TIMEOUT') continue;
  try { last.set(name, JSON.parse(body)); } catch (_) {}
}
if (last.size === 0) {
  console.log('SYSTRACE none (the page was not opened with systrace=1, or published nothing)');
}
for (const [name, data] of last) {
  console.log('SYSTRACE ' + name + ' frames=' + data.frames + ' spikeFrames=' + data.spikeFrames + ' spikeMs=' + data.spikeMs + ' gpuLateFrames=' + data.gpuLateFrames + ' previousCpuMs=' + data.previousCpuMs + ' previousDoneMs=' + data.previousDoneMs + ' previousDoneFrames=' + data.previousDoneFrames);
  console.log('name | ms over spike frames | share | max ms | frames');
  for (const row of data.top.slice(0, Number(process.env.SYSTRACE_ROWS || 15))) {
    const share = data.spikeMs > 0 ? (100 * row.totalMs / data.spikeMs).toFixed(1) + '%' : '-';
    console.log(row.name + ' | ' + row.totalMs.toFixed(1) + ' | ' + share + ' | ' + row.maxMs.toFixed(1) + ' | ' + row.frames);
  }
}
