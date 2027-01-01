'use strict';

const WINDOW_S = 5;
const FEWEST_FPS = 5;
const SAG_S = 10;
const SAG_SHARE = 0.6;
const FEWEST_SETTLED_S = 10;

const middle = (list) => [...list].sort((a, b) => a - b)[list.length >> 1];
const mean = (list) => list.reduce((sum, n) => sum + n, 0) / list.length;

function sagged(perSecond, building) {
  const calm = (from) => perSecond.filter((_, i) => i >= from && building[i] === 0);
  let worst = null;
  for (let i = 0; i + SAG_S <= perSecond.length; i++) {
    if (!building.slice(i, i + SAG_S).every((n) => n > 0)) continue;
    const later = calm(i + SAG_S), settled = later.length >= FEWEST_SETTLED_S ? later : calm(0);
    if (settled.length < FEWEST_SETTLED_S) continue;
    const fps = mean(perSecond.slice(i, i + SAG_S)), usual = middle(settled);
    if (fps < SAG_SHARE * usual && (!worst || fps / usual < worst.fps / worst.usual)) worst = { fps, usual, at: i };
  }
  return worst ? ['frames drop while shaders are built: ' + worst.fps.toFixed(1) + ' a second for ' + SAG_S + ' s, ' + worst.at + ' s after the reveal, against ' + worst.usual + ' once built'] : [];
}

function stalled(perSecond) {
  let worst = null;
  for (let i = 0; i + WINDOW_S <= perSecond.length; i++) {
    const fps = perSecond.slice(i, i + WINDOW_S).reduce((sum, n) => sum + n, 0) / WINDOW_S;
    if (fps < FEWEST_FPS && (!worst || fps < worst.fps)) worst = { fps, at: i };
  }
  return worst ? ['the game stopped answering: ' + worst.fps.toFixed(1) + ' frames a second for ' + WINDOW_S + ' s, ' + worst.at + ' s after the reveal'] : [];
}

const MOST_GAP_MS = 2000;

function gapped(longest) {
  return longest && longest.ms > MOST_GAP_MS ? ['the picture froze: ' + (longest.ms / 1000).toFixed(1) + ' s without a frame, ' + Math.round(longest.at / 1000) + ' s after the reveal'] : [];
}

module.exports = { stalled, sagged, gapped };
