import { test } from "node:test";
import assert from "node:assert/strict";
import { refusalOf } from "./adapter.mjs";

const page = (adapter, search = "") => ({ isSecureContext: true, location: { search }, navigator: { gpu: { requestAdapter: async () => adapter } } });

test("a page without a graphics device says so", async () => {
  assert.match((await refusalOf(page(null)))[0], /no graphics device/);
});

test("a software adapter is refused before anything heavy is loaded, unless the address asks for it", async () => {
  const software = { info: { isFallbackAdapter: true } };
  assert.match((await refusalOf(page(software)))[0], /without its graphics card/);
  assert.equal(await refusalOf(page(software, "?software=1")), null);
  assert.equal(await refusalOf(page({ info: { isFallbackAdapter: false } })), null);
});
