import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { deflateSync, inflateSync } from "node:zlib";
import { fetchAssets } from "./assets.mjs";
import { ROOT } from "./convert.mjs";
import { Evaluator } from "./evaluate.mjs";
import { Library } from "./library.mjs";
import { Shelf, ask, each, keep, measure, rateOf, setLimits, sha } from "./net.mjs";
import { SHOWN, pictureUses, plainPicture, shapeReads, standIn, standsIn } from "./pictures.mjs";
import { isFaithful, kindOf, looksSame, shrink, FIRST_PICTURES, previewsOf, rungOf, smaller } from "./publish-media.mjs";
import { ignoreList } from "./site.mjs";
import { World } from "./world.mjs";

const temp = () => mkdtempSync(join(tmpdir(), "spawn-media-"));
const serve = async (answer) => { const server = createServer(answer); server.unref(); await new Promise((ok) => server.listen(0, "127.0.0.1", ok)); return { at: `http://127.0.0.1:${server.address().port}`, done: () => new Promise((ok) => { server.closeAllConnections(); server.close(ok); }) }; };
const noise = (count, seed = 1) => { const out = Buffer.alloc(count); for (let i = 0, h = seed; i < count; i++) { h = (Math.imul(h, 1664525) + 1013904223) | 0; out[i] = h >>> 24; } return out; };

for (const ranges of [true, false]) test(`a file that is cut goes on from what is there${ranges ? "" : ", also when the door knows no ranges"}`, async () => {
  const whole = noise(300000), asked = [];
  const door = await serve((request, answer) => {
    const range = /bytes=(\d+)-/.exec(request.headers.range ?? ""), from = ranges && range ? Number(range[1]) : 0;
    asked.push(range ? Number(range[1]) : null);
    answer.writeHead(from ? 206 : 200, { etag: '"one"', "content-length": whole.length - from, ...(from ? { "content-range": `bytes ${from}-${whole.length - 1}/${whole.length}` } : {}) });
    if (asked.length === 1) { answer.write(whole.subarray(0, 120000)); setTimeout(() => answer.destroy(), 50); } else answer.end(whole.subarray(from));
  });
  const cache = temp(), path = await new Shelf(cache).bring("a", `${door.at}/a`);
  assert.ok(readFileSync(path).equals(whole));
  assert.deepEqual([asked.length, asked[0], asked[1] > 0], [2, null, true]);
  assert.deepEqual(readdirSync(dirname(path)).filter((n) => /part|lock/.test(n)), []);
  await door.done(); rmSync(cache, { recursive: true });
});

test("the next run goes on too, and starts over when the file is another", async () => {
  let version = noise(200000), tag = '"v1"', cut = true;
  const door = await serve((request, answer) => {
    const from = Number(/bytes=(\d+)-/.exec(request.headers.range ?? "")?.[1] ?? 0);
    if (cut && from) { answer.destroy(); return; }
    answer.writeHead(from ? 206 : 200, { etag: tag, "content-length": version.length - from, ...(from ? { "content-range": `bytes ${from}-${version.length - 1}/${version.length}` } : {}) });
    if (cut) { answer.write(version.subarray(0, 90000)); setTimeout(() => answer.destroy(), 50); } else answer.end(version.subarray(from));
  });
  const cache = temp();
  await assert.rejects(new Shelf(cache).bring("a", `${door.at}/a`, { stalls: 1 }).then(() => new Shelf(cache).bring("a", `${door.at}/a`, { stalls: 1 })), /bytes are kept/);
  cut = false; version = noise(150000, 9); tag = '"v2"';
  assert.ok(readFileSync(await new Shelf(cache).bring("a", `${door.at}/a`)).equals(version));
  await door.done(); rmSync(cache, { recursive: true });
});

test("names of the same file share one download, one at a time or together", async () => {
  const whole = noise(4000000);
  let sent = 0;
  const door = await serve((_, answer) => { answer.writeHead(200, { etag: '"same"', "content-length": whole.length }); let at = 0; const go = () => { if (answer.destroyed || at >= whole.length) { answer.end(); return; } const piece = whole.subarray(at, at + 65536); at += piece.length; sent += piece.length; answer.write(piece); setTimeout(go, 4); }; go(); });
  for (const atOnce of [1, 2]) {
    const cache = temp(), shelf = new Shelf(cache);
    sent = 0;
    await each(["a", "b"], async (key) => assert.ok(readFileSync(await shelf.bring(key, `${door.at}/${key}`)).equals(whole)), atOnce);
    assert.ok(sent < whole.length * 1.9, `${atOnce}: ${sent}`);
    rmSync(cache, { recursive: true });
  }
  assert.deepEqual(await measure(`${door.at}/a`), { bytes: whole.length, etag: '"same"' });
  await door.done();
});

test("one connection unless more are asked for, and no faster than asked", async () => {
  let open = 0, most = 0;
  const door = await serve((_, answer) => { open++; most = Math.max(most, open); setTimeout(() => { answer.end(noise(20000)); open--; }, 20); });
  const names = ["a", "b", "c", "d"], all = () => each(names, (n) => ask(`${door.at}/${n}`));
  await all(); assert.equal(most, 1);
  setLimits({ atOnce: 3 }); await all(); assert.equal(most, 3);
  setLimits({ rate: rateOf("100k") });
  const from = performance.now(); await all();
  assert.ok(performance.now() - from > 700);
  setLimits({});
  assert.throws(() => rateOf("fast"));
  await door.done();
});

test("a picture's use says what may be done to it", () => {
  const game = temp(), held = temp();
  writeFileSync(join(game, "a.js"), `export const textures = { sky: { source: "cdn/1.png" }, atlas: { source: "cdn/2.png" }, bark: { source: "cdn/3.png", format: "rgba8unorm" }, gateDepth: { source: "cdn/4.png" }, twice: { source: "cdn/5.png" } };
export const shader = \`fn a() -> vec4f { return textureSample(sky, clampSampler, uv) + textureLoad(atlas, p, 0) + textureSample(bark, repeatSampler, uv) + textureSample(twice, repeatSampler, uv); }\`;
export const other = () => files.bytes("cdn/5.png");`);
  const world = new World(game, Library.local(held)), use = pictureUses(world, ["a.js"], []);
  assert.deepEqual([1, 2, 3, 4, 5].map((n) => { const u = use(`cdn/${n}.png`); return [u.kind, u.halve]; }), [["colour", true], ["colour", false], ["data", true], ["data", true], ["data", false]]);
  assert.equal(use("cdn/a.glb").kind, "file");
  assert.ok(new Evaluator(world));
  assert.equal(kindOf(standIn("cdn/a.png").bytes), ".png"); assert.equal(kindOf(standIn("cdn/a.glb").bytes), ".glb"); assert.equal(standIn("cdn/a.bin"), null);
  rmSync(game, { recursive: true }); rmSync(held, { recursive: true });
});

test("a stand-in leaves something of a model whose shape or outline is cut from its picture", () => {
  const shaped = "fn depthAt(uv: vec2f) -> f32 { return textureSampleLevel(depths, near, uv, 0.).a; } fn vertex(v: VertexInput) -> VertexOutput { if (depthAt(v.uv) < .002) { return VertexOutput(vec3f()); } return VertexOutput(v.at); } fn fragment(c: VertexOutput) -> vec4f { return textureSample(paint, near, c.uv); }";
  const cut = "fn leaf(uv: vec2f) -> vec4f { return textureSample(leaves, near, uv); } fn fragment(c: VertexOutput) -> vec4f { let k = leaf(c.uv); if (k.a < .6) { discard; } return k; }", glow = "fn fragment(c: VertexOutput) -> vec4f { return textureSample(glow, near, c.uv); }";
  const shapeOf = shapeReads([shaped, cut, glow]), alphaOf = (shape) => inflateSync(standIn("cdn/a.png", { shape }).bytes.subarray(41, -16))[4];
  assert.deepEqual(["depths", "paint", "leaves", "glow"].map(shapeOf), ["depth", null, "cut", null]);
  assert.deepEqual(["depth", "cut", null].map(alphaOf), [128, 255, 0]);
});

test("a file that a published site shows stands in whole, and git leaves it out", async () => {
  const cache = temp(), shelf = new Shelf(cache), path = `${shelf.at("cdn/sheet.png")}.shown`, shown = noise(300000);
  mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, shown);
  const got = await fetchAssets(new Map([["cdn/sheet.png", {}], ["cdn/other.png", {}]]), { cache, offline: true, remote: true, useOf: () => ({ kind: "colour", halve: false, normal: false }) }), of = (name) => got.later.find((f) => f.names.includes(name));
  assert.ok(got.files.get(got.media["cdn/sheet.png"]).equals(shown));
  assert.equal(of("cdn/sheet.png").here, SHOWN); assert.equal(of("cdn/sheet.png").sha256, undefined);
  assert.deepEqual([standsIn(of("cdn/sheet.png")), standsIn(of("cdn/other.png"))], [false, true]);
  assert.equal(ignoreList(got.later), `/${got.media["cdn/sheet.png"]}\n`);
  rmSync(cache, { recursive: true });
});

test("remote media are listed, stood in for, and kept out of git when they are here", async () => {
  const cache = temp(), key = (name) => join(cache, sha(name).slice(0, 2), sha(name)), large = noise(300000);
  keep(key("cdn/here.png"), large); keep(key("cdn/little.png"), Buffer.from("x")); keep(key("cdn/none.png"), Buffer.alloc(0));
  keep(key("cdn/set.pbr.json"), Buffer.from(JSON.stringify({ maps: { basecolor: "https://example.invalid/b.png", normal: "https://example.invalid/n.png" } })));
  for (const name of ["cdn/twin1.png", "cdn/twin2.png"]) keep(`${key(name)}.head`, JSON.stringify({ etag: '"t"', bytes: 9 }));
  const names = new Map(["cdn/here.png", "cdn/little.png", "cdn/none.png", "cdn/set.pbr.json", "cdn/twin1.png", "cdn/twin2.png", "cdn/m.glb"].map((n) => [n, {}]));
  const got = await fetchAssets(names, { cache, offline: true, remote: true });
  assert.deepEqual([got.failed, got.missing], [[], ["cdn/none.png"]]);
  assert.equal(got.media["cdn/twin1.png"], got.media["cdn/twin2.png"]);
  assert.deepEqual(got.later.map((f) => [f.names.join(), f.bytes, f.kind, f.here === "itself"]).sort(), [["cdn/here.png", 300000, "file", true], ["cdn/m.glb", null, "file", false], ["cdn/m.glb.rig", null, "file", false], ["cdn/set.pbr.json basecolor", null, "colour", false], ["cdn/set.pbr.json normal", null, "data", false], ["cdn/twin1.png,cdn/twin2.png", 9, "file", false]]);
  assert.equal(got.media["cdn/m.glb.rig"], undefined);
  const set = JSON.parse(got.files.get(got.sets[0]));
  assert.ok(got.files.has(set.maps.basecolor) && got.files.has(set.maps.normal));
  rmSync(cache, { recursive: true });
});

const tools = (() => { try { execFileSync(process.env.CWEBP ?? "cwebp", ["-version"], { stdio: "ignore" }); return true; } catch { return false; } })();
const png = (w, h, at) => { const raw = Buffer.alloc(h * (1 + w * 4)); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) raw.set(at(x, y), y * (1 + w * 4) + 1 + x * 4); const small = plainPicture([0, 0, 0, 0], 1), body = deflateSync(raw), crc = (b) => { let c = 0xffffffff; for (const v of b) { c ^= v; for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1; } const out = Buffer.alloc(4); out.writeUInt32BE((c ^ 0xffffffff) >>> 0); return out; }; const head = Buffer.from(small.subarray(12, 29)); head.writeUInt32BE(w, 4); head.writeUInt32BE(h, 8); const data = Buffer.concat([Buffer.from("IDAT"), body]), size = Buffer.alloc(4); size.writeUInt32BE(body.length); return Buffer.concat([small.subarray(0, 12), head, crc(head), size, data, crc(data), small.subarray(-12)]); };

test("pictures get smaller by their use, and data keep every bit", { skip: !tools && "cwebp is not here" }, () => {
  const soft = png(2400, 1200, (x, y) => { const grain = (Math.imul(x * 7919 + y * 104729, 1664525) >>> 16) % 7, light = 110 + 60 * Math.sin(x / 90) * Math.cos(y / 70) + grain; return [light + 20, light, light - 30, 255]; });
  const half = smaller(soft, { kind: "colour", halve: true }), dataHalf = smaller(soft, { kind: "data", halve: true, normal: true }), full = smaller(soft, { kind: "colour", halve: false }), data = smaller(soft, { kind: "data", halve: false });
  assert.equal(half.size, "2400x1200to1200x600"); assert.equal(full.size, "2400x1200"); assert.equal(data.how, "exact"); assert.deepEqual([dataHalf.how, dataHalf.size], ["exact", "2400x1200to1200x600"]); assert.match(full.how, /^q9/);
  assert.ok(half.bytes.length < full.bytes.length && full.bytes.length < data.bytes.length && data.bytes.length < soft.length);
  const holes = png(64, 64, (x, y) => [x * 4, y * 4, (x * y) & 255, (x + y) & 1 ? 0 : 200]), kept = smaller(holes, { kind: "data", halve: false }), dir = temp();
  if (kept.how === "exact") { writeFileSync(join(dir, "a.webp"), kept.bytes); execFileSync(process.env.DWEBP ?? "dwebp", ["-quiet", "-pam", join(dir, "a.webp"), "-o", join(dir, "a.pam")]); const pam = readFileSync(join(dir, "a.pam")), at = pam.indexOf("ENDHDR\n") + 7; for (let y = 0; y < 64; y++) for (let x = 0; x < 64; x++) assert.deepEqual([...pam.subarray(at + (y * 64 + x) * 4, at + (y * 64 + x) * 4 + 4)], [x * 4, y * 4, (x * y) & 255, (x + y) & 1 ? 0 : 200]); }
  assert.equal(kept.how, "exact");
  rmSync(dir, { recursive: true });
  const flat = { width: 1, height: 1, depth: 4, pixels: Buffer.from([1, 2, 3, 4]) };
  assert.ok(looksSame(flat, flat)); assert.ok(!looksSame(flat, { ...flat, pixels: Buffer.from([1, 2, 3, 5]) })); assert.ok(!looksSame(flat, { ...flat, pixels: Buffer.from([90, 2, 3, 4]) }));
});

test("a large sheet that only lossless would keep has its colours rounded, never its alpha", { skip: !tools && "cwebp is not here" }, () => {
  const noise = (x, y, c) => Math.imul(x * 73856093 ^ y * 19349663 ^ c * 83492791, 2654435761) >>> 24;
  const sheet = png(640, 640, (x, y) => [noise(x, y, 0), noise(x, y, 1), noise(x, y, 2), noise(x, y, 3)]);
  const colour = smaller(sheet, { kind: "colour", halve: false }), normal = smaller(sheet, { kind: "data", halve: false, normal: true }), data = smaller(sheet, { kind: "data", halve: false });
  assert.deepEqual([colour.how, normal.how, data.how === "r4"], ["r4", "r4", false]);
  assert.ok(colour.bytes.length < sheet.length * 0.85);
  const dir = temp();
  writeFileSync(join(dir, "a.webp"), colour.bytes);
  execFileSync(process.env.DWEBP ?? "dwebp", ["-quiet", "-pam", join(dir, "a.webp"), "-o", join(dir, "a.pam")]);
  const pam = readFileSync(join(dir, "a.pam")), pixels = pam.subarray(pam.indexOf("ENDHDR\n") + 7);
  let colourOff = 0, alphaOff = 0;
  for (let i = 0; i < pixels.length; i++) {
    const x = (i >> 2) % 640, y = (i >> 2) / 640 | 0, off = Math.abs(pixels[i] - noise(x, y, i & 3));
    if ((i & 3) === 3) alphaOff = Math.max(alphaOff, off); else colourOff = Math.max(colourOff, off);
  }
  assert.deepEqual([colourOff, alphaOff], [2, 0]);
});

test("large pictures get previews by their area that keep thin parts, a large table is late, and previews fit the budget", { skip: !tools && "cwebp is not here" }, () => {
  const sheet = png(1200, 2400, (x, y) => (x % 160 >= 70 && x % 160 < 90 ? [200, 150, 90, 255] : [0, 0, 0, 0])), grain = noise(1200 * 2400 * 3, 7), filler = png(1200, 2400, (x, y) => { const at = (y * 1200 + x) * 3; return x % 160 >= 70 && x % 160 < 90 ? [grain[at], grain[at + 1], grain[at + 2], 255] : [0, 0, 0, 0]; });
  assert.equal(previewsOf(sheet, { kind: "data", halve: false }), null);
  const made = previewsOf(filler, { kind: "data", halve: false }), sizes = made.rungs.map((rung) => rung.length);
  assert.deepEqual([made.wide, made.high], [1200, 2400]); assert.ok(sizes[0] > sizes[2] && sizes[2] > sizes[3] && sizes[3] > sizes[5], String(sizes));
  assert.deepEqual(previewsOf(png(600, 600, (x, y) => { const at = (y * 600 + x) * 3; return [grain[at], grain[at + 1], grain[at + 2], 255]; }), { kind: "data", halve: false }), { late: true });
  assert.equal(rungOf([made], 0, 1e9), 0); assert.equal(rungOf([made], 100, 100 + sizes[2]), 2); assert.equal(rungOf([made], 1e9), sizes.length - 1); assert.ok(FIRST_PICTURES > 1e6);
});

test("shrinking by picking keeps a thin opaque part that the middle of its block misses", () => {
  const line = { width: 8, height: 4, depth: 4, pixels: Buffer.alloc(8 * 4 * 4) };
  for (let y = 0; y < 4; y++) line.pixels.set([9, 8, 7, 255], (y * 8 + 1) * 4);
  assert.deepEqual([...shrink(line, 2, 1, "pick").pixels], [9, 8, 7, 255, 0, 0, 0, 0]);
});

test("a preview that says other numbers than the picture it stands for is not faithful", () => {
  const picture = (value) => ({ width: 64, height: 64, depth: 4, pixels: Buffer.from(Array.from({ length: 64 * 64 }, (_, i) => [value(i % 64, i >> 6), 0, 0, 255]).flat()) });
  const cells = picture((x, y) => (((x >> 4) + (y >> 4)) & 1) * 255), table = picture((x, y) => (x * 97 + y * 57) & 255);
  assert.ok(isFaithful(cells, shrink(cells, 8, 8, "pick")));
  assert.ok(!isFaithful(table, shrink(table, 8, 8, "pick")));
});

test("data are averaged as plain numbers, normals keep their length, and colours do not bleed from empty pixels", () => {
  const flat = (depth, ...pixels) => ({ width: 2, height: 1, depth, pixels: Buffer.from(pixels) }), one = (p, how) => [...shrink(p, 1, 1, how).pixels];
  assert.deepEqual(one(flat(4, 0, 100, 200, 0, 100, 200, 0, 255), "plain"), [50, 150, 100, 128]);
  assert.deepEqual(one(flat(4, 0, 100, 200, 0, 100, 200, 0, 255), "colour"), [100, 200, 0, 128]);
  assert.deepEqual(one(flat(4, 0, 100, 200, 0, 100, 200, 0, 255), "pick"), [100, 200, 0, 255]);
  const [x, y, z] = one(flat(4, 255, 128, 128, 9, 128, 128, 255, 9), "normal");
  assert.ok(Math.abs(Math.hypot(x / 127.5 - 1, y / 127.5 - 1, z / 127.5 - 1) - 1) < 0.02 && x === z);
  assert.deepEqual(one(flat(3, 10, 20, 30, 30, 40, 50), "normal"), [20, 30, 40]);
});

test("the published site fetches once, keeps it in its release, and never deploys with a hole", { skip: !tools && "cwebp is not here" }, async () => {
  const grain = noise(900 * 600 * 4, 5), picture = png(900, 600, (x, y) => [grain[(y * 900 + x) * 4] & 31, grain[(y * 900 + x) * 4 + 1] & 31, grain[(y * 900 + x) * 4 + 2] & 31, 255]), mixed = noise(700 * 700 * 3, 11), table = png(700, 700, (x, y) => { const at = (y * 700 + x) * 3; return [mixed[at], mixed[at + 1], mixed[at + 2], 255]; }), model = standIn("a.glb").bytes, assets = new Map(), counts = { source: 0 };
  let release = null, next = 1, lost = false, damaged = false;
  const door = await serve((request, answer) => {
    const url = new URL(request.url, "http://x"), json = (status, value) => { answer.writeHead(status, { "content-type": "application/json" }); answer.end(JSON.stringify(value)); }, body = [];
    request.on("data", (d) => body.push(d)).on("end", () => {
      if (url.pathname.startsWith("/store/")) { counts.source++; if (url.pathname.endsWith(".rig")) { answer.writeHead(204); answer.end(); } else if (lost) { answer.writeHead(404); answer.end(); } else { answer.writeHead(200); answer.end(url.pathname.endsWith(".glb") ? model : url.pathname.endsWith("table.png") ? table : picture); } return; }
      assert.equal(request.headers.authorization, "Bearer t0ken");
      if (url.pathname === "/api/repos/o/r/releases/tags/media") return release ? json(200, release) : json(404, {});
      if (url.pathname === "/api/repos/o/r/releases" && request.method === "POST") { release = { id: 5, upload_url: `${door.at}/upload{?name,label}` }; return json(201, release); }
      if (url.pathname === "/api/repos/o/r/releases/5/assets") return json(200, [...assets.values()].map(({ id, name }) => ({ id, name, state: "uploaded" })));
      if (url.pathname === "/upload") { const id = next++; assets.set(id, { id, name: url.searchParams.get("name"), bytes: Buffer.concat(body) }); return json(201, {}); }
      const one = assets.get(Number(url.pathname.split("/").pop()));
      if (request.method === "DELETE") { assets.delete(one.id); answer.writeHead(204); return answer.end(); }
      answer.writeHead(200); answer.end(damaged ? Buffer.from("no") : one.bytes);
    });
  });
  const lay = () => {
    const root = temp(), put = (path, text) => { mkdirSync(dirname(join(root, path)), { recursive: true }); writeFileSync(join(root, path), text); }, a = "media/" + "a".repeat(24) + ".png", b = "media/" + "b".repeat(24) + ".glb", c = "media/" + "c".repeat(24) + ".rig", set = "media/" + "d".repeat(24) + ".json", e = "media/" + "e".repeat(24) + ".png";
    put(a, "stand-in"); put(set, JSON.stringify({ maps: { basecolor: a } })); put("index.html", `<img src="${a}">`); put("CONVERSION.md", "# C\n"); put("game/load.mjs", "export default {};\n");
    put("game/media.mjs", `export default ${JSON.stringify({ "cdn/a.png": a, "cdn/b.glb": b, "cdn/s.pbr.json": set, "cdn/e.png": e }, null, 1)};\n`);
    const from = (n) => `${door.at}/store/${n}`;
    const t = "media/" + "f".repeat(24) + ".png";
    put(t, "stand-in");
    put("media.json", JSON.stringify({ sets: [set], first: { code: ["index.html"], media: [a, set, t] }, files: [{ names: ["cdn/t.png"], at: t, from: from("table.png"), bytes: null, kind: "data", halve: false }, { names: ["cdn/a.png"], at: a, from: from("a.png"), bytes: picture.length, kind: "data", halve: false }, { names: ["cdn/e.png"], at: e, from: from("e.png"), bytes: null, sha256: createHash("sha256").update(picture).digest("hex"), kind: "data", halve: false }, { names: ["cdn/b.glb"], at: b, from: from("b.glb"), bytes: null, kind: "file", halve: false }, { names: ["cdn/b.glb.rig"], at: c, from: from("b.glb.rig"), bytes: null, kind: "file", halve: false, optional: true }] }));
    return { root, a, set };
  };
  const run = (root) => new Promise((ok) => execFile(process.execPath, [join(ROOT, "scripts/spawn/publish-media.mjs"), root], { env: { ...process.env, GITHUB_API_URL: `${door.at}/api`, GITHUB_REPOSITORY: "o/r", GITHUB_TOKEN: "t0ken", MEDIA_PAUSE_MS: "10", GITHUB_STEP_SUMMARY: "" } }, (error, out, err) => ok({ code: error?.code ?? 0, out: out + err })));
  const one = lay(), first = await run(one.root);
  assert.equal(first.code, 0, first.out); assert.doesNotMatch(first.out, /t0ken|::/);
  const media = JSON.parse(readFileSync(join(one.root, "game/media.mjs"), "utf8").replace(/^export default |;\s*$/g, ""));
  assert.match(media["cdn/a.png"], /\.webp$/); assert.equal(media["cdn/a.png"], media["cdn/e.png"]); assert.ok(!existsSync(join(one.root, one.a)));
  const set = media["cdn/s.pbr.json"];
  for (const at of Object.values(media)) assert.ok(statSync(join(one.root, at)).size > 0, at);
  assert.ok(readFileSync(join(one.root, "index.html"), "utf8").includes(media["cdn/a.png"]) && readFileSync(join(one.root, set), "utf8").includes(media["cdn/a.png"]));
  assert.ok(set !== one.set && !existsSync(join(one.root, one.set)));
  assert.match(readFileSync(join(one.root, "CONVERSION.md"), "utf8"), /lossless WebP/);
  assert.equal(assets.size, 4); assert.equal(counts.source, 5);
  const start = JSON.parse(readFileSync(join(one.root, "media.json"), "utf8")).first.media;
  assert.equal(start.length, 3); assert.deepEqual(start.slice(0, 2), [media["cdn/a.png"], set]); for (const at of start) assert.ok(existsSync(join(one.root, at)), at);
  const load = JSON.parse(readFileSync(join(one.root, "game/load.mjs"), "utf8").replace(/^export default |;\s*$/g, ""));
  const previews = (root) => JSON.parse(readFileSync(join(root, "game/previews.mjs"), "utf8").replace(/^export default |;\s*$/g, "")), shown = previews(one.root)[media["cdn/a.png"]];
  assert.deepEqual([Object.keys(previews(one.root)).length, shown.wide, shown.high], [2, 900, 600]);
  assert.deepEqual(previews(one.root)[start[2]], { late: true, bytes: statSync(join(one.root, start[2])).size });
  assert.ok(statSync(join(one.root, shown.at)).size < statSync(join(one.root, media["cdn/a.png"])).size / 3);
  assert.deepEqual(Object.keys(load.media), start); for (const at of start) assert.ok(load.media[at] > 0 && (at === set || load.media[at] === statSync(join(one.root, at)).size), at); assert.ok(load.page > 0);
  assert.match(readFileSync(join(one.root, "CONVERSION.md"), "utf8"), /before the first frame/);
  lost = true;
  const two = lay(), second = await run(two.root);
  assert.equal(second.code, 0, second.out); assert.equal(readFileSync(join(two.root, "game/media.mjs"), "utf8"), readFileSync(join(one.root, "game/media.mjs"), "utf8"));
  assert.deepEqual(previews(two.root), previews(one.root));
  damaged = true;
  const three = lay(), third = await run(three.root);
  assert.equal(third.code, 1); assert.match(third.out, /damaged/); assert.match(third.out, /not deployed/);
  await door.done(); for (const l of [one, two, three]) rmSync(l.root, { recursive: true });
});
