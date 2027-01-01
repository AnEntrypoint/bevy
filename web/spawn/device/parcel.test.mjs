import test from "node:test";
import assert from "node:assert/strict";
import { unpacks } from "./parcel.mjs";

const never = () => new Promise(() => {});

for (const [what, serviceWorker] of [
  ["registers", { register: never }],
  ["becomes ready", { register: async () => ({}), ready: never() }],
  ["takes the page over", { register: async () => ({}), ready: Promise.resolve(), addEventListener() {} }],
]) {
  test("a page whose service worker never " + what + " loads the plain files", { timeout: 15000 }, async (t) => {
    const was = Object.getOwnPropertyDescriptor(globalThis, "navigator");
    Object.defineProperty(globalThis, "navigator", { value: { serviceWorker }, configurable: true });
    globalThis.caches = { delete: async () => true };
    t.after(() => { Object.defineProperty(globalThis, "navigator", was); delete globalThis.caches; });
    t.mock.method(console, "warn", () => {});
    assert.equal(await unpacks({ id: "x", parts: [] }, () => {}), false);
  });
}
