import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { asks, brings, bringsBlob, hashIn } from "./lasting.mjs";
import { bring } from "./progress.mjs";
import { setSite, siteUrl, workerName } from "./site.mjs";
import { files } from "./store.mjs";
import { fetching } from "../../spawn6/draw/models.mjs";
import { reads } from "../draw/unpack.mjs";

const nameOf = (bytes, extension) => `media/${createHash("sha256").update(bytes).digest("hex").slice(0, 24)}.${extension}`;
const glb = (() => { const bytes = new Uint8Array(20); bytes.set([0x67, 0x6c, 0x54, 0x46, 2, 0, 0, 0, 20]); return bytes; })();
const cut = glb.slice(0, 12), GLB = nameOf(glb, "glb"), PNG = nameOf(glb, "png"), SMALL = "media/" + "a".repeat(24) + ".png", BIN = nameOf(Uint8Array.of(1, 2, 3, 4), "bin");
const MEDIA = { "cdn/value.a.glb": GLB, "cdn/value.b.png": SMALL, "cdn/value.c.png": PNG, "cdn/value.d.bin": BIN };
function site(t, more = {}, answer = () => new Response(glb)) {
  setSite({ id: "t", lasting: true, media: MEDIA, previews: { [SMALL]: { at: SMALL, wide: 9, high: 9 } }, ...more });
  t.after(() => setSite({}));
  const asked = [];
  t.mock.method(globalThis, "fetch", async (url, how) => { asked.push([String(url).slice(siteUrl("").length), how?.cache ?? "default", how?.headers?.range ?? null]); return answer(asked.length, how); });
  return asked;
}

test("a name that is the hash of its bytes comes from the browser's own copy, however old", async (t) => {
  const asked = site(t);
  await files.bytes("cdn/value.a.glb");
  await fetching.bytes(siteUrl(GLB));
  await reads.bytes(new URL(siteUrl(GLB)));
  assert.equal((await bringsBlob(siteUrl(GLB))).blob.size, 20);
  assert.deepEqual(asked, Array(4).fill([GLB, "force-cache", null]));
});

test("a stand-in, a file without a hash, a foreign one and a site that is not published yet are asked for as ever", async (t) => {
  const asked = site(t);
  await files.bytes("cdn/value.b.png");
  await brings(siteUrl("vendor/gltf/basis.wasm"));
  assert.equal(hashIn("https://elsewhere.example/" + GLB), null);
  setSite({ id: "t", media: MEDIA });
  await files.bytes("cdn/value.a.glb");
  assert.deepEqual(asked.map(([, cache]) => cache), ["default", "default", "default"]);
});

test("a kept answer that says the file is absent, or a file cut short, is asked for once more past the copy", async (t) => {
  let asked = site(t, {}, (turn) => (turn === 1 ? new Response("", { status: 404 }) : new Response(glb)));
  assert.equal((await files.bytes("cdn/value.a.glb")).length, 20);
  assert.deepEqual(asked.map(([, cache]) => cache), ["force-cache", "reload"]);
  t.mock.restoreAll();
  asked = site(t, {}, (turn) => new Response(turn === 1 ? cut : glb));
  assert.equal((await files.bytes("cdn/value.a.glb")).length, 20);
  assert.deepEqual(asked.map(([, cache]) => cache), ["force-cache", "reload"]);
  t.mock.restoreAll();
  asked = site(t, {}, () => new Response("", { status: 404 }));
  assert.equal(await files.bytes("cdn/value.a.glb"), null);
  assert.equal(asked.length, 2);
});

test("a file that only looks odd but has the bytes its name says is not asked for again", async (t) => {
  const asked = site(t);
  assert.equal((await brings(siteUrl(PNG))).bytes.length, 20);
  assert.equal(asked.length, 1);
});

test("a part of a file comes from the copy too, and a part of the wrong length is asked for again", async (t) => {
  const part = (bytes) => new Response(bytes, { status: 206, headers: { "content-range": "bytes 1-2/4" } });
  let asked = site(t, {}, () => part(Uint8Array.of(2, 3)));
  const got = await files.bytes("cdn/value.d.bin.1_2");
  assert.deepEqual([[...got], got.total], [[2, 3], 4]);
  assert.deepEqual(asked.map(([, ...how]) => how), [["force-cache", "bytes=1-2"]]);
  t.mock.restoreAll();
  asked = site(t, {}, (turn) => part(turn === 1 ? Uint8Array.of(2) : Uint8Array.of(2, 3)));
  assert.deepEqual([...await files.bytes("cdn/value.d.bin.1_2")], [2, 3]);
  assert.deepEqual(asked.map(([, ...how]) => how), [["force-cache", "bytes=1-2"], ["reload", "bytes=1-2"]]);
  t.mock.restoreAll();
  asked = site(t, {}, () => new Response("", { status: 416 }));
  assert.equal(await files.bytes("cdn/value.d.bin.7_9"), null);
  assert.equal(asked.length, 1);
});

test("a broken line is no broken file: the caller asks again in its own time", async (t) => {
  const asked = site(t, {}, () => { throw new TypeError("Failed to fetch"); });
  await assert.rejects(asks(siteUrl(GLB)), /Failed to fetch/);
  assert.equal(asked.length, 1);
});

test("what is brought ahead of the first frame uses the copy, and a worker knows the names too", async (t) => {
  site(t);
  const asked = [], at = { textContent: "", dataset: {}, append() {}, after() {}, remove() {}, setAttribute() {}, replaceChildren() {} };
  globalThis.document = { getElementById: () => at, createElement: () => ({ ...at }) };
  t.after(() => { delete globalThis.document; });
  t.mock.method(globalThis, "fetch", async (url, how) => { asked.push([how.cache ?? "default", how.priority]); return new Response(glb); });
  await bring({ page: 1, code: {}, media: { [GLB]: 20, [SMALL]: 5 } }, {});
  await new Promise((done) => setTimeout(done, 20));
  assert.deepEqual(asked, [["force-cache", "low"], ["default", "low"]]);
  assert.equal(JSON.parse(workerName()).spawn.lasting, true);
});

test("every place that reads media asks through the one door", async () => {
  for (const path of ["draw/unpack.mjs", "device/store.mjs", "../spawn6/draw/pictures.mjs", "../spawn6/draw/models.mjs", "../spawn6/draw/scripted.mjs", "../spawn6/draw/ground.mjs", "../spawn6/page/audio.mjs", "../spawn6/page/panels.mjs", "../spawn6/page/fonts.mjs"]) assert.doesNotMatch(await readFile(new URL("../" + path, import.meta.url), "utf8"), /(?<![\w.])fetch\(/, path);
});
