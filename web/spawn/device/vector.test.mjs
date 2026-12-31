import test from "node:test";
import assert from "node:assert/strict";
import { isVector, sizedVector, bitmapFrom } from "./vector.mjs";

const bytes = (text) => new TextEncoder().encode(text);

test("an SVG picture is known by its text, a raster picture is not", () => {
  assert.equal(isVector(bytes('<svg viewBox="0 0 24 24"/>')), true);
  assert.equal(isVector(bytes('\ufeff<?xml version="1.0"?>\n<!-- globe -->\n<svg></svg>')), true);
  assert.equal(isVector(new Uint8Array([137, 80, 78, 71, 13, 10])), false);
  assert.equal(isVector(bytes("<html></html>")), false);
});

test("an SVG without a size of its own is given one from its view box", () => {
  assert.match(sizedVector('<svg viewBox="0 0 24 12"><path stroke-width="2"/></svg>'), /^<svg width="256" height="128" viewBox/);
  assert.match(sizedVector('<svg width="100%" viewBox="0 0 24 24"></svg>'), /^<svg width="256" height="256" viewBox/);
  assert.equal(sizedVector('<svg width="48" height="48px" viewBox="0 0 24 24"></svg>'), '<svg width="48" height="48px" viewBox="0 0 24 24"></svg>');
});

test("an SVG is decoded through an image element, everything else straight from its bytes", async () => {
  const given = [], was = { createImageBitmap: globalThis.createImageBitmap, Image: globalThis.Image };
  globalThis.Image = class Image { async decode() {} };
  globalThis.createImageBitmap = async (source, ...more) => { given.push([source.constructor.name, more]); return {}; };
  try {
    await bitmapFrom(bytes('<svg viewBox="0 0 24 24"/>'), { premultiplyAlpha: "none" });
    await bitmapFrom(new Uint8Array([137, 80, 78, 71]));
    assert.deepEqual(given, [["Image", [{ premultiplyAlpha: "none" }]], ["Blob", []]]);
  } finally { Object.assign(globalThis, was); }
});
