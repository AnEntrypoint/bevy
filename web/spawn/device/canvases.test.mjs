import { test } from "node:test";
import assert from "node:assert/strict";
import { keepCanvasesOnProcessor } from "./canvases.mjs";

test("every 2D canvas is asked to stay on the processor and other contexts are asked as before", () => {
  class OffscreenCanvas { getContext(type, options) { return [type, options]; } }
  keepCanvasesOnProcessor({ OffscreenCanvas });
  const canvas = new OffscreenCanvas();
  assert.deepEqual(canvas.getContext("2d"), ["2d", { willReadFrequently: true }]);
  assert.deepEqual(canvas.getContext("2d", { alpha: false, willReadFrequently: false }), ["2d", { alpha: false, willReadFrequently: true }]);
  assert.deepEqual(canvas.getContext("webgpu"), ["webgpu", undefined]);
});
