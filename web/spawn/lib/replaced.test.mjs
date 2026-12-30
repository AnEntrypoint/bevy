import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { registerHooks } from "node:module";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { analyse, exportsOf, parse } from "../../../scripts/spawn/ast.mjs";
import { Evaluator } from "../../../scripts/spawn/evaluate.mjs";
import { Translator } from "../../../scripts/spawn/wgsl.mjs";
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

const noiseBuild = existsSync(cache) ? readdirSync(cache).map((name) => join(cache, name)).find((dir) => existsSync(join(dir, "noise/noise.js"))) : undefined;
const asked = (call) => { try { return call(); } catch { return "threw"; } };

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

test("bevy's noise answers bit for bit as the library does", { skip: noiseBuild ? false : skip }, async () => {
  const theirs = await import(pathToFileURL(join(noiseBuild, "noise/noise.js")).href).catch(() => assert.fail("the library noise did not load"));
  const edges = [undefined, null, true, "3.5", NaN, -Infinity, Infinity, 0, -0, 1, -1, 7, -13, 0.5, -0.5, 5e-324, -5e-324, 2 ** 31 - 0.5, 2 ** 31, 2 ** 31 + 0.5, -(2 ** 31) - 0.5, 2 ** 32 + 0.5, 2 ** 53, 1e20, -1e20, 1e300];
  const same = (name, at) => {
    const own = name === "noise2" ? noise2(...at) : noise3(...at), library = asked(() => theirs[name](...at));
    if (!Object.is(own, library)) assert.fail(`${name}(${at.map(String).join(", ")}) is ${own}, the library says ${library}`);
  };
  for (const x of edges) for (const y of edges) {
    same("noise2", [x, y]);
    for (const z of edges) same("noise3", [x, y, z]);
  }
  for (const reach of [4, 300, 1e5, 2 ** 25, 2 ** 34]) for (let i = 1; i <= 20000; i++) {
    const at = [0.6180339887, 0.4142135624, 0.7320508076].map((step) => ((i * step) % 1 * 2 - 1) * reach);
    same("noise2", at.slice(0, 2));
    same("noise3", at);
    same("noise2", [Math.round(at[0]), at[1]]);
    same("noise3", [at[0], Math.round(at[1]), Math.round(at[2])]);
  }
  for (let i = -40; i <= 40; i++) for (let j = -40; j <= 40; j++) {
    same("noise2", [i, j]);
    same("noise2", [i + 0.5, j + 0.25]);
    same("noise3", [i, j, i - j]);
    same("noise3", [i + 0.5, j + 0.25, 7]);
  }
});

test("bevy's noise can be written as WGSL", () => {
  const text = readFileSync(new URL("./noise/noise.js", import.meta.url), "utf8"), ast = parse(text, "noise.js", []), scopes = analyse(ast);
  const evaluator = new Evaluator({ module: () => ({ ast, text, scopes, exports: exportsOf(ast) }), resolve: () => null, hasExport: () => false, exportNames: () => new Set() }, {});
  const translator = new Translator(evaluator), module = evaluator.module("noise.js");
  for (const name of ["noise2", "noise3"]) {
    translator.root = { scope: scopes.top };
    assert.match(translator.text(module.frame.cells.get(scopes.top.names.get(name)), name).text, new RegExp(`fn ${name}\\(`));
  }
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
