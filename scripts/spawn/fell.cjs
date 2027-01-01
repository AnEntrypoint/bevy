'use strict';

const FELL_M = 4;
const LEAPT_M = 6;
const SAMPLE_MS = 250;

function fell(samples) {
  let high = null, before = null;
  for (const body of samples) {
    if (!body) continue;
    const moved = before && before[0] === body[0] && Math.hypot(body[1] - before[1], body[3] - before[3]) < LEAPT_M;
    if (!moved) high = null;
    before = body;
    high = high === null ? body[2] : Math.max(high, body[2]);
  }
  if (high === null || high - before[2] < FELL_M) return [];
  return ['fell through the floor: the player dropped ' + (high - before[2]).toFixed(1) + ' m, from y ' + high.toFixed(1) + ' to ' + before[2].toFixed(1) + ', and stayed down'];
}

module.exports = { fell, SAMPLE_MS };
