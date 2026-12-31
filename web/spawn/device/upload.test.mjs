import test from "node:test";
import assert from "node:assert/strict";
import { files, storage } from "./store.mjs";
import { setSite, site, mediaUrl } from "./site.mjs";

function database() {
  const rows = new Map();
  const store = {
    get: (key) => ({ result: rows.get(JSON.stringify(key)) }),
    put: (value, key) => { rows.set(JSON.stringify(key), value); return {}; },
    getAllKeys: () => ({ result: [...rows.keys()].map((key) => JSON.parse(key)) }),
  };
  const base = { transaction: () => { const deal = { objectStore: () => store }; queueMicrotask(() => deal.oncomplete()); return deal; } };
  return { rows, open: () => { const ask = { result: base }; queueMicrotask(() => ask.onsuccess()); return ask; } };
}
const held = database();
globalThis.indexedDB = held;
held.rows.set(JSON.stringify(["upload", "uploads/00000000000000ff.png"]), new Blob([Uint8Array.of(9, 8, 7)], { type: "image/png" }));
setSite({ id: "uploading", media: { "art/a.png": "media/a", "art/deep/b.png": "media/b", "artful.png": "media/c" } });

let chosen = null;
globalThis.document = {
  body: { append: () => {} },
  createElement: () => { const heard = {}; return { style: {}, files: chosen ? [chosen] : [], remove: () => {}, addEventListener: (name, fn) => { heard[name] = fn; }, click: () => queueMicrotask(() => heard[chosen ? "change" : "cancel"]()) }; },
};
const fileOf = (bytes, name, type) => Object.assign(new Blob([Uint8Array.from(bytes)], { type }), { name });

test("what was uploaded before is read back by its path", async () => {
  assert.deepEqual([...await files.bytes("uploads/00000000000000ff.png")], [9, 8, 7]);
  assert.equal(files.inSite("uploads/00000000000000ff.png"), true);
  assert.equal(await files.bytes("uploads/1111111111111111.png"), null);
});

test("an upload answers a path that files, pictures and sound load, and is kept", async () => {
  chosen = fileOf([1, 2, 3], "Me.PNG", "image/png");
  const path = await files.upload();
  assert.match(path, /^uploads\/[0-9a-f]{16}\.png$/);
  assert.equal(files.upload.why, undefined);
  assert.deepEqual([...await files.bytes(path)], [1, 2, 3]);
  assert.match(mediaUrl(path), /^blob:/);
  assert.equal(files.url(path), mediaUrl(path));
  assert.ok(held.rows.has(JSON.stringify(["upload", path])));
  assert.equal(await storage.read(path), undefined);
  chosen = fileOf([4], "a.ogg", "audio/ogg");
  assert.match(await files.upload("sound"), /\.ogg$/);
});

test("an upload that cannot be had answers null and says why", async () => {
  chosen = null;
  assert.equal(await files.upload("video"), null);
  assert.equal(files.upload.why, "no file was chosen");
  chosen = fileOf([1], "a.ogg", "audio/ogg");
  assert.equal(await files.upload(), null);
  assert.match(files.upload.why, /not a picture/);
  for (const kind of ["model", "nothing", "paste"]) { assert.equal(await files.upload(kind), null, kind); assert.ok(files.upload.why, kind); }
});

test("a drop needs no press, and a paste takes what was copied", async (t) => {
  const heard = {};
  globalThis.addEventListener = (name, fn) => { heard[name] = fn; };
  globalThis.removeEventListener = (name) => { delete heard[name]; };
  t.after(() => { delete globalThis.addEventListener; delete globalThis.removeEventListener; });
  const dropping = files.upload("drop");
  heard.drop({ preventDefault: () => {}, dataTransfer: { files: [fileOf([5, 5], "d.webp", "image/webp")] } });
  assert.match(await dropping, /\.webp$/);
  assert.deepEqual(Object.keys(heard), []);
  Object.defineProperty(globalThis.navigator, "clipboard", { configurable: true, value: { read: async () => [{ types: ["text/plain", "image/png"], getType: async (type) => new Blob(["p"], { type }) }] } });
  assert.match(await files.upload("paste"), /\.png$/);
});

test("a folder's list holds what is inside it, and a save throws what was refused", async () => {
  assert.deepEqual(await files.list("art"), ["art/a.png", "art/deep/b.png"]);
  assert.deepEqual(await files.list("art/deep/"), ["art/deep/b.png"]);
  assert.ok((await files.list("uploads")).length >= 3);
  assert.equal((await files.list()).length, Object.keys(site.media).length);
  await assert.rejects(files.save([{ path: "a.txt", text: "x", was: null }], "why"), (error) => typeof error.refused === "string" && error.moved === undefined);
});
