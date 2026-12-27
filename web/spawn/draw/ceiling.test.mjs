import { test } from "node:test";
import assert from "node:assert/strict";
import { bytesOfTexture, ceils } from "./ceiling.mjs";
import { loading } from "../device/shell.mjs";

test("the bytes of a texture count its smaller copies, layers and blocks", () => {
  assert.equal(bytesOfTexture({ size: [4, 4], format: "rgba8unorm", mipLevelCount: 3 }), 84);
  assert.equal(bytesOfTexture({ size: { width: 8, height: 8, depthOrArrayLayers: 2 }, format: "bc7-rgba-unorm" }), 128);
});

test("a page that asks past the ceiling loses its device and is told once", () => {
  const was = loading.fail, told = []; loading.fail = (title) => told.push(title);
  let destroyed = 0;
  const device = { destroy() { destroyed++; }, createBuffer: () => ({ destroy() {} }) };
  try {
    ceils(device, 100);
    const first = device.createBuffer({ size: 80 });
    first.destroy(); first.destroy();
    device.createBuffer({ size: 90 });
    assert.equal(destroyed, 0);
    device.createBuffer({ size: 20 }); device.createBuffer({ size: 20 });
    assert.deepEqual([destroyed, told.length], [1, 1]);
  } finally { loading.fail = was; }
});
