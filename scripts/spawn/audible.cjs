'use strict';

const fs = require('node:fs');
const path = require('node:path');

const FLOOR = 0.0015;
const HELD = 4;
const FIRST_ROUND = 20;
const SLOWEST = 0.9;
const NOT_THERE = /the site has no script .*program|\.(mp3|ogg|wav|m4a|flac|opus)\b.*(not on this site|the site has no)/i;
const CONTINUOUS = { program: /\bkind\s*:\s*["'`]program["'`]/, vibe: /\bkind\s*:\s*["'`]vibe["'`]/, music: /\bmusic\.(play|crossfade)\s*\(/, loop: /\baudio\s*:\s*\{[^{}]*\bloop\s*:\s*(true|!0)/ };
const TRIGGERED = { shot: /\bplaySound\s*\(/, own: /\bnew\s+(AudioContext|Audio)\b/ };

function textsIn(folder) {
  const out = [];
  for (const entry of fs.readdirSync(folder, { withFileTypes: true, recursive: true })) {
    if (entry.isFile() && /\.(m?js|json)$/.test(entry.name)) out.push(fs.readFileSync(path.join(entry.parentPath, entry.name), 'utf8'));
  }
  return out;
}

function usesSound(site) {
  const game = path.join(site, 'game');
  const texts = fs.existsSync(game) ? textsIn(game) : [];
  const has = (rules) => Object.entries(rules).filter(([, rule]) => texts.some((text) => rule.test(text))).map(([name]) => name);
  return { continuous: has(CONTINUOUS), triggered: has(TRIGGERED) };
}

const heard = (samples) => samples.filter((one) => one.level > FLOOR || one.media > 0).length;

function clockRate(samples) {
  const ran = samples.filter((one) => one.clock !== null);
  const half = ran.slice(Math.floor(ran.length / 2));
  const wall = half.length > 1 ? half.at(-1).wall - half[0].wall : 0;
  return wall > 1 ? (half.at(-1).clock - half[0].clock) / wall : null;
}

function verdict({ declared, revealed, before, after, touched = null, missing = [], said = [] }) {
  const peak = Math.max(0, ...after.map((one) => one.level)), loud = heard(after), states = after.at(-1)?.states ?? [], rate = clockRate(after);
  const facts = 'peak level ' + peak.toFixed(5) + ', ' + loud + ' of ' + after.length + ' samples audible, ' + heard(before) + ' before input, audio contexts ' + (states.join(',') || 'none') + ', audio clock ' + (rate === null ? 'not running' : rate.toFixed(2) + ' of real time');
  const tapFacts = touched && 'one touch tap: ' + heard(touched) + ' of ' + touched.length + ' samples audible, audio contexts ' + (touched.at(-1)?.states.join(',') || 'none');
  const lines = [facts, ...(tapFacts ? [tapFacts] : []), 'declared ' + JSON.stringify(declared)];
  const faults = [...missing.map((one) => 'sound file not fetched: ' + one), ...said.filter((one) => NOT_THERE.test(one)).map((one) => 'missing from the site: ' + one.split(' Error:')[0])];
  if (!revealed) return { code: 3, lines: [...lines, 'unchecked: the game was never revealed'] };
  if (states.length && !states.includes('running')) faults.push('silent: no audio context runs after a click and key presses');
  else if (loud < HELD && declared?.continuous.length) faults.push('silent: the game plays ' + declared.continuous.join(' and ') + ' sound and nothing came out');
  if (rate !== null && rate < SLOWEST) faults.push('broken up: the audio clock ran at ' + rate.toFixed(2) + ' of real time');
  if (touched?.at(-1)?.states.length && !touched.at(-1).states.includes('running')) faults.push('silent after one touch tap: no audio context runs');
  else if (touched && heard(after.slice(0, FIRST_ROUND)) >= HELD && heard(touched) < HELD) faults.push('silent after one touch tap although one click was enough');
  if (faults.length) return { code: 2, lines: [...lines, ...faults] };
  if (loud >= HELD) return { code: 0, lines };
  return { code: 3, lines: [...lines, 'unchecked: no continuous sound is declared and the walk triggered none'] };
}

module.exports = { usesSound, verdict, heard, FLOOR };
