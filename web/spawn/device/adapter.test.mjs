import { test } from "node:test";
import assert from "node:assert/strict";
import { refusalOf } from "./adapter.mjs";

const page = (adapter, search = "") => ({ isSecureContext: true, location: { search }, navigator: { gpu: { requestAdapter: async () => adapter } } });

test("a page without a graphics device says so", async () => {
  assert.match((await refusalOf(page(null)))[0], /no graphics device/);
});

test("a browser that gives a graphics device only when software is asked for offers the slow way, and takes it only then", async () => {
  const asked = [], spare = { info: { isFallbackAdapter: true } };
  const gives = () => ({ async requestAdapter(how) { asked.push(how); return how?.forceFallbackAdapter ? spare : null; } });
  const refused = { isSecureContext: true, location: { search: "" }, navigator: { gpu: gives() } };
  assert.equal((await refusalOf(refused))[2], "software");
  assert.equal(await refused.navigator.gpu.requestAdapter(), null);
  const slow = { isSecureContext: true, location: { search: "?software=1" }, navigator: { gpu: gives() } };
  assert.equal(await refusalOf(slow), null);
  assert.equal(await slow.navigator.gpu.requestAdapter({ powerPreference: "high-performance" }), spare);
  assert.equal((await refusalOf(page(null)))[2], undefined);
});

test("a software adapter is refused before anything heavy is loaded, unless the address asks for it", async () => {
  const software = { info: { isFallbackAdapter: true } };
  assert.match((await refusalOf(page(software)))[0], /without its graphics card/);
  assert.equal(await refusalOf(page(software, "?software=1")), null);
  assert.equal(await refusalOf(page({ info: { isFallbackAdapter: false } })), null);
});
