#!/usr/bin/env node
'use strict';
const fs = require('node:fs');
const { readNames, shorten } = require('./lib/wasm-names.cjs');

const [, , file, namesFile, seconds = '25', top = '60'] = process.argv;
if (!file || !namesFile) {
  console.error('usage: profile-systems.cjs <cpuprofile> <names> [last seconds] [rows]');
  process.exit(2);
}
const profile = JSON.parse(fs.readFileSync(file, 'utf8'));
const names = readNames(namesFile);
const nodes = new Map(profile.nodes.map((node) => [node.id, node]));
const self = new Map();
let at = profile.startTime;
const from = profile.endTime - Number(seconds) * 1e6;
profile.samples.forEach((sample, index) => {
  at += profile.timeDeltas[index];
  if (at >= from) self.set(sample, (self.get(sample) || 0) + (profile.timeDeltas[index + 1] || 0));
});
const nameOf = (node) => {
  const raw = node.callFrame.functionName;
  const match = /wasm-function\[(\d+)\]|\$func(\d+)/.exec(raw);
  return (match && names && names.get(Number(match[1] ?? match[2]))) || raw;
};
const inclusive = new Map();
const total = (node) => {
  const sum = (node.children || []).reduce((acc, child) => acc + total(nodes.get(child)), self.get(node.id) || 0);
  inclusive.set(node.id, sum);
  return sum;
};
total(profile.nodes[0]);
const perSecond = (us) => us / 1e3 / Number(seconds);
const systems = new Map();
let executor = 0;
const walk = (node, underExecutor) => {
  const name = nameOf(node);
  const isExecutor = /single_threaded::SingleThreadedExecutor.*::run/.test(name);
  if (isExecutor) executor += self.get(node.id) || 0;
  if (underExecutor && !isExecutor) systems.set(shorten(name), (systems.get(shorten(name)) || 0) + inclusive.get(node.id));
  for (const child of node.children || []) walk(nodes.get(child), isExecutor);
};
walk(profile.nodes[0], false);
const idle = [...nodes.values()].filter((node) => node.callFrame.functionName === '(idle)').reduce((acc, node) => acc + (self.get(node.id) || 0), 0);
const collector = [...nodes.values()].filter((node) => node.callFrame.functionName === '(garbage collector)').reduce((acc, node) => acc + (self.get(node.id) || 0), 0);
console.log(JSON.stringify({
  busy: +perSecond(inclusive.get(profile.nodes[0].id) - idle).toFixed(2),
  executorSelf: +perSecond(executor).toFixed(2),
  gc: +perSecond(collector).toFixed(2),
  systems: Object.fromEntries([...systems].sort((a, b) => b[1] - a[1]).slice(0, Number(top)).map(([name, us]) => [name, +perSecond(us).toFixed(2)])),
}, null, 1));
