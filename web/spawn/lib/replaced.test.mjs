import assert from "node:assert/strict";
import { existsSync, readdirSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { noise2, noise3 } from "./noise/noise.js";
import { sentence } from "./sentence.mjs";

const cache = fileURLToPath(new URL("../../../target/spawn-library", import.meta.url));
const build = existsSync(cache) ? readdirSync(cache).map((name) => join(cache, name)).find((dir) => existsSync(join(dir, "avatar/person.js"))) : undefined;
const skip = build ? false : "no library cache in target/spawn-library";

registerHooks({ resolve(specifier, context, next) {
  if (build && specifier.startsWith("lib/")) {
    const bare = join(build, specifier.slice(4)), found = [join(bare, `${specifier.split("/").at(-1)}.js`), `${bare}.js`, `${bare}.mjs`, bare].find((path) => /\.m?js$/.test(path) && existsSync(path));
    if (found) return { url: pathToFileURL(found).href, shortCircuit: true };
  }
  if (build && specifier === "./person.library.js") return { url: pathToFileURL(join(build, "avatar/person.js")).href, shortCircuit: true };
  return next(specifier, context);
} });

const numbers = [undefined, NaN, -Infinity, -70000, -1, -0.5, 0, 0.25, 1, 1.6, 2, 3, 255, 256, 40000, 70000000, Infinity];
const texts = ["", "a", "abc", "person", "\u00e9", "\u20ac", "\u{1f600}"];

test("noise is zero on the lattice, smooth between, and within one of zero", () => {
  let low = 0, high = 0;
  for (let i = 0; i < 20000; i++) {
    const x = (i * 0.6180339) % 97, y = (i * 0.4142135) % 89, v = noise2(x, y);
    low = Math.min(low, v, noise3(x, y, x - y)); high = Math.max(high, v);
    assert.ok(Math.abs(noise2(x + 1e-6, y) - v) < 1e-4);
  }
  assert.ok(low >= -1.01 && low < -0.6 && high <= 1.01 && high > 0.6);
  assert.deepEqual([noise2(3, -7), noise3(2, 3, 4)].map(Math.abs), [0, 0]);
});

test("a sentence is its error under the sentence's name", () => {
  const error = new Error("boom");
  assert.equal(sentence("light-suns", error), error);
  assert.deepEqual([error.name, error.message], ["light-suns", "boom"]);
});

test("bevy's person arithmetic answers as the library does", { skip }, async () => {
  const [theirs, ours] = await Promise.all([import(pathToFileURL(join(build, "avatar/person.js")).href), import("./avatar/person.js")]);
  for (const a of numbers) {
    assert.deepEqual(ours.unpack8(a), theirs.unpack8(a), `unpack8 ${a}`);
    for (const b of numbers) for (const c of numbers) {
      assert.ok(Object.is(ours.clamp(a, b, c), theirs.clamp(a, b, c)), `clamp ${a} ${b} ${c}`);
      assert.ok(Object.is(ours.smooth(a, b, c), theirs.smooth(a, b, c)), `smooth ${a} ${b} ${c}`);
      assert.ok(Object.is(ours.pack8([a, b, c]), theirs.pack8([a, b, c])), `pack8 ${a} ${b} ${c}`);
    }
  }
  for (const text of texts) assert.equal(ours.hashOf(text), theirs.hashOf(text), text);
  assert.notEqual(ours.clamp, theirs.clamp);
});
