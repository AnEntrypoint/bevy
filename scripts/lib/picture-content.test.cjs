'use strict';

const assert = require('node:assert/strict');
const { test } = require('node:test');
const { contentOf } = require('./picture-content.cjs');

const picture = (width, height, colourAt) => {
  const rgb = Buffer.alloc(width * height * 3);
  for (let i = 0; i < width * height; i += 1) rgb.set(colourAt(i % width, Math.floor(i / width)), i * 3);
  return { width, height, rgb };
};

test('a white page with a button, a black page and a flat fade are empty, a varied picture is not', () => {
  assert.equal(contentOf(picture(960, 540, (x, y) => (x > 900 && y < 50 ? [120, 120, 124] : [255, 255, 255]))).isEmpty, true);
  assert.equal(contentOf(picture(960, 540, () => [0, 0, 0])).isEmpty, true);
  assert.equal(contentOf(picture(960, 540, (x) => [x >> 7, x >> 7, x >> 7])).isEmpty, true);
  assert.equal(contentOf(picture(960, 540, (x, y) => [x & 255, y & 255, (x * y) & 255])).isEmpty, false);
});
