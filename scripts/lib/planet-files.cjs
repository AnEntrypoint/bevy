'use strict';
const fs = require('fs');
const path = require('path');

const root = path.join(__dirname, '..', '..');
const SWITCH = 'site.mjs';
const ALLOWED = 'export const site = { planet: true };\n';
const REFUSED = 'export const site = { planet: false };\n';
const PLANET_FILES = ['planet-host.mjs', 'pump-worker.js', 'planet-terrain.gz.bin', 'bevy-game-wasm.js', 'bevy-game-wasm_bg.wasm'];
const TABLES = ['height/climate_1337_128_7.bin', 'height/sea_bias_1337_128.bin', 'planet_sky/atmosphere_luts_half.bin'].map((name) => path.join('crates', 'planet', 'src', name));
const SHADERS = 'shaders/planet/';
const MARK_BYTES = 64;

const isPlanetFile = (address) => /^(planet-|pump-worker|bevy-game-wasm)/.test(path.posix.basename(address.split(/[?#]/)[0]));

const markOf = (bytes) => {
  for (let at = 0; at + MARK_BYTES <= bytes.length; at += 1) {
    const mark = bytes.subarray(at, at + MARK_BYTES);
    const zeroRun = mark.some((byte, i) => i > 0 && byte === 0 && mark[i - 1] === 0);
    if (!zeroRun && new Set(mark).size >= MARK_BYTES / 2 && mark.some((byte) => byte >= 128)) return mark;
  }
  throw new Error('the file has no stretch that would show it inside another file');
};

const planetIn = (wasm) => TABLES.filter((name) => wasm.includes(markOf(fs.readFileSync(path.join(root, name))))).concat(wasm.includes(SHADERS) ? [SHADERS] : []);

const buildFaults = (dir) => {
  const [full, bare] = ['bevy-game-wasm_bg.wasm', 'bevy-game-bare_bg.wasm'].map((name) => planetIn(fs.readFileSync(path.join(dir, name))));
  const unseen = TABLES.concat(SHADERS).filter((name) => !full.includes(name));
  return bare.map((name) => 'the build without the planet carries ' + name).concat(unseen.map((name) => 'the full build shows no trace of ' + name + ', so its absence elsewhere proves nothing'));
};

module.exports = { SWITCH, ALLOWED, REFUSED, PLANET_FILES, isPlanetFile, markOf, buildFaults };
