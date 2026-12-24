'use strict';

const SITES = 30;

function summarizeAllocations(heap, label, seconds) {
  const bySite = new Map();
  let total = 0;
  const walk = (node, parents) => {
    const name = label(node.callFrame);
    const chain = [name, ...parents].filter((n) => n !== '(root)').slice(0, 2).join(' < ');
    if (node.selfSize) {
      bySite.set(chain, (bySite.get(chain) || 0) + node.selfSize);
      total += node.selfSize;
    }
    for (const child of node.children || []) walk(child, [name, ...parents].slice(0, 3));
  };
  walk(heap.head, []);
  return { kbPerSecond: +(total / 1024 / seconds).toFixed(1), bySite: [...bySite.entries()].sort((a, b) => b[1] - a[1]).slice(0, SITES).map(([site, bytes]) => [site.slice(0, 220), +(bytes / 1024 / seconds).toFixed(1)]) };
}

module.exports = { summarizeAllocations };
