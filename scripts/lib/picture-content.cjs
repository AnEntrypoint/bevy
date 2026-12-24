'use strict';

const fs = require('node:fs');
const { readPng } = require('./png-read.cjs');

const LARGEST_SHARE = 0.85;
const FEWEST_COLOURS = 32;
const SEEN_PIXELS = 20;
const OF_PIXELS = 960 * 540;
const FEWEST_PIXELS = 4;

function contentOf({ width, height, rgb }) {
  const counts = new Uint32Array(32768);
  for (let at = 0; at < rgb.length; at += 3) counts[((rgb[at] >> 3) << 10) | ((rgb[at + 1] >> 3) << 5) | (rgb[at + 2] >> 3)] += 1;
  const seen = Math.max(FEWEST_PIXELS, Math.round(SEEN_PIXELS * width * height / OF_PIXELS));
  let largest = 0, colours = 0;
  for (let key = 0; key < counts.length; key += 1) {
    if (counts[key] > counts[largest]) largest = key;
    if (counts[key] >= seen) colours += 1;
  }
  const colour = '#' + [largest >> 10, (largest >> 5) & 31, largest & 31].map((v) => Math.round(v * 255 / 31).toString(16).padStart(2, '0')).join('');
  const share = counts[largest] / (width * height);
  return { share, colours, colour, isEmpty: share > LARGEST_SHARE || colours < FEWEST_COLOURS };
}

const sayContent = ({ share, colours, colour }) => Math.round(share * 1000) / 10 + '% is ' + colour + ', ' + colours + ' colours';
const contentOfFile = (file) => contentOf(readPng(fs.readFileSync(file)));

module.exports = { contentOf, contentOfFile, sayContent };
