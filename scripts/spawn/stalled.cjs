'use strict';

const WINDOW_S = 5;
const FEWEST_FPS = 5;

function stalled(perSecond) {
  let worst = null;
  for (let i = 0; i + WINDOW_S <= perSecond.length; i++) {
    const fps = perSecond.slice(i, i + WINDOW_S).reduce((sum, n) => sum + n, 0) / WINDOW_S;
    if (fps < FEWEST_FPS && (!worst || fps < worst.fps)) worst = { fps, at: i };
  }
  return worst ? ['the game stopped answering: ' + worst.fps.toFixed(1) + ' frames a second for ' + WINDOW_S + ' s, ' + worst.at + ' s after the reveal'] : [];
}

module.exports = { stalled };
