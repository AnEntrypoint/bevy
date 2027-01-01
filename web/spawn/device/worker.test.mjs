import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { names } from "../core/contract.mjs";
import * as worker from "./worker.mjs";
import * as device from "./device.mjs";

test("a worker has every name of the contract but those a thread keeps from the browser", () => {
  assert.deepEqual(Object.keys(names).filter((n) => names[n] !== "core/weak.mjs" && !(n in worker)), []);
});

test("it reaches no file of the page's core", async () => {
  const seen = new Set();
  const walk = async (url) => {
    if (seen.has(url.href)) return;
    seen.add(url.href);
    for (const m of (await readFile(url, "utf8")).matchAll(/from "(\.[^"]+)"/g)) await walk(new URL(m[1], url));
  };
  await walk(new URL("./worker.mjs", import.meta.url));
  assert.deepEqual([...seen].map((u) => u.split("/").at(-1)).sort(), ["again.mjs", "cpu.mjs", "faults.mjs", "forms.mjs", "keys.mjs", "lasting.mjs", "natives.mjs", "site.mjs", "store.mjs", "tally.mjs", "vector.mjs", "worker.mjs"]);
});

test("its world is empty and its calls do nothing", () => {
  const { having, on, gpu, time, keys, pointer, page, worldPosition, groupOf, hasAuthority, withAuthority, me, canvas, mainCamera } = worker;
  let n = 0;
  for (const _ of having("a", "b")) n++;
  having("a").forEach(() => n++);
  assert.deepEqual([n, having("a").length, having("a").map(String), having("a").some(Boolean), having("a").every(Boolean), having("a").find(Boolean)], [0, 0, [], false, true, undefined]);
  on("frame", () => n++).wake();
  assert.deepEqual([n, time.now, worldPosition({}, []), groupOf({}), hasAuthority({}), withAuthority(() => 4)], [0, 0, false, 0, false, 4]);
  assert.deepEqual([me, canvas, mainCamera], [undefined, undefined, undefined]);
  assert.deepEqual([gpu.features.has("subgroups"), gpu.limits.none, gpu.writeBuffer([1])], [false, undefined, undefined]);
  assert.deepEqual([...keys], [...device.keys]);
  assert.deepEqual([keys.held(), pointer.down, page.carried() & 1], [false, false, 0]);
});
