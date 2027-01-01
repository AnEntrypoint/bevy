import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const RULES = "4", TAG = "media", SIDE = 2048, WEBP_SIDE = 16383, CLOSE_DB = 40, FAR_STEPS = 24, FAR_SHARE = 0.0005, PREVIEW_FROM = 500000, LATE_FROM = 1e6, PREVIEW_SIDE = 256, PREVIEW_PART = 8, PREVIEW_STEPS = 32, PREVIEW_SHARE = 0.5, NEAR_LEVELS = [40, 60], NEAR_WORTH = 0.85, ROUND_FROM = 1e6, ROUND_STEP = 4;
export const FIRST_PICTURES = 6e6;
const PREVIEW_RUNGS = [[512 * 512, PREVIEW_SIDE], [362 * 362, PREVIEW_SIDE], [PREVIEW_SIDE * PREVIEW_SIDE, PREVIEW_SIDE], [0, PREVIEW_SIDE], [0, 128], [0, 64]];
export const isPicture = (path) => /\.(png|jpe?g|webp)$/.test(path);
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const rest = (ms) => new Promise((ok) => setTimeout(ok, ms));
const TYPES = { ".webp": "image/webp", ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".glb": "model/gltf-binary" };

async function ask(url, options = {}, { tries = 5, ms = 120000, pause = Number(process.env.MEDIA_PAUSE_MS ?? 3000) } = {}) {
  let last;
  for (let k = 0; k < tries; k++) {
    const stop = new AbortController(), ring = () => setTimeout(() => stop.abort(), ms);
    let bell = ring(), wait = pause * (k + 1);
    try {
      const answer = await fetch(url, { ...options, signal: stop.signal }), parts = [];
      if (answer.body) for await (const part of answer.body) { parts.push(part); clearTimeout(bell); bell = ring(); }
      if (answer.status !== 429 && answer.status < 500) return { status: answer.status, headers: answer.headers, bytes: Buffer.concat(parts) };
      last = new Error(`HTTP ${answer.status}`);
      const after = Number(answer.headers.get("retry-after"));
      if (after > 0) wait = Math.min(after, 120) * 1000;
    } catch (error) { last = new Error(error.cause?.code ?? error.name); } finally { clearTimeout(bell); }
    if (k + 1 < tries) await rest(wait);
  }
  throw last;
}

export function kindOf(bytes) {
  const word = (at, count) => bytes.toString("latin1", at, at + count);
  if (word(1, 3) === "PNG" && bytes[0] === 137) return ".png";
  if (word(0, 4) === "RIFF" && word(8, 4) === "WEBP") return ".webp";
  if (bytes[0] === 255 && bytes[1] === 216) return ".jpg";
  if (word(0, 4) === "glTF") return ".glb";
  return "";
}
function pngFacts(bytes) {
  const seen = new Set();
  for (let at = 8; at + 8 <= bytes.length; at += bytes.readUInt32BE(at) + 12) { const type = bytes.toString("latin1", at + 4, at + 8); seen.add(type); if (type === "IDAT") break; }
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20), plain: bytes[24] <= 8 && !seen.has("acTL") && !seen.has("iCCP") && !seen.has("cICP") && (seen.has("sRGB") || !(seen.has("gAMA") || seen.has("cHRM"))) };
}
function readPam(bytes) {
  const end = bytes.indexOf("ENDHDR\n"), head = bytes.toString("latin1", 0, end), width = Number(/WIDTH (\d+)/.exec(head)[1]), height = Number(/HEIGHT (\d+)/.exec(head)[1]), depth = Number(/DEPTH (\d+)/.exec(head)[1]);
  return { width, height, depth, pixels: bytes.subarray(end + 7) };
}
export function looksSame(a, b) {
  if (a.width !== b.width || a.height !== b.height || a.depth !== b.depth || a.pixels.length !== b.pixels.length) return false;
  let sum = 0, seen = 0, far = 0;
  for (let i = 0; i < a.pixels.length; i += a.depth) {
    if (a.depth === 4) { if (a.pixels[i + 3] !== b.pixels[i + 3]) return false; if (a.pixels[i + 3] === 0) continue; }
    let worst = 0;
    for (let c = 0; c < 3; c++) { const d = Math.abs(a.pixels[i + c] - b.pixels[i + c]); sum += d * d; if (d > worst) worst = d; }
    seen++; if (worst > FAR_STEPS) far++;
  }
  return seen === 0 || (far <= seen * FAR_SHARE && (sum === 0 || 10 * Math.log10((255 * 255 * seen * 3) / sum) >= CLOSE_DB));
}

function coveredAt(pixels, width, x0, x1, y0, y1, cx, cy) {
  let covered = 0, best = -1, far = Infinity;
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
    const at = (y * width + x) * 4;
    if (pixels[at + 3] < 128) continue;
    covered++;
    const away = (x - cx) ** 2 + (y - cy) ** 2;
    if (away < far) { far = away; best = at; }
  }
  return covered * 4 >= (x1 - x0) * (y1 - y0) ? best : -1;
}

export function rounded({ width, height, depth, pixels }) {
  const out = Buffer.from(pixels);
  for (let i = 0; i < out.length; i += depth) for (let c = 0; c < 3; c++) out[i + c] = Math.min(255, Math.floor((out[i + c] + ROUND_STEP / 2) / ROUND_STEP) * ROUND_STEP);
  return { width, height, depth, pixels: out };
}

export function shrink({ width, height, depth, pixels }, w, h, how) {
  const out = Buffer.alloc(w * h * depth), sum = new Float64Array(4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const to = (y * w + x) * depth;
    const x0 = Math.floor((x * width) / w), x1 = Math.ceil(((x + 1) * width) / w), y0 = Math.floor((y * height) / h), y1 = Math.ceil(((y + 1) * height) / h);
    if (how === "pick") {
      const cx = Math.floor(((x + 0.5) * width) / w), cy = Math.floor(((y + 0.5) * height) / h);
      let at = (cy * width + cx) * depth;
      if (depth === 4 && pixels[at + 3] < 128) { const covered = coveredAt(pixels, width, x0, x1, y0, y1, cx, cy); if (covered >= 0) at = covered; }
      pixels.copy(out, to, at, at + depth);
      continue;
    }
    let count = 0, weight = 0, long = 0;
    sum.fill(0);
    for (let j = y0; j < y1; j++) for (let i = x0; i < x1; i++) {
      const at = (j * width + i) * depth, a = how === "colour" && depth === 4 ? pixels[at + 3] : 1;
      for (let c = 0; c < 3; c++) sum[c] += pixels[at + c] * a;
      if (depth === 4) sum[3] += pixels[at + 3];
      if (how === "normal") long += Math.hypot(pixels[at] / 127.5 - 1, pixels[at + 1] / 127.5 - 1, pixels[at + 2] / 127.5 - 1);
      weight += a; count++;
    }
    for (let c = 0; c < 3; c++) sum[c] = weight > 0 ? sum[c] / weight : 0;
    if (how === "normal" && Math.abs(long / count - 1) < 0.1) { const nx = sum[0] / 127.5 - 1, ny = sum[1] / 127.5 - 1, nz = sum[2] / 127.5 - 1, size = Math.hypot(nx, ny, nz); if (size > 0.01) { sum[0] = (nx / size + 1) * 127.5; sum[1] = (ny / size + 1) * 127.5; sum[2] = (nz / size + 1) * 127.5; } }
    for (let c = 0; c < 3; c++) out[to + c] = Math.round(sum[c]);
    if (depth === 4) out[to + 3] = Math.round(sum[3] / count);
  }
  return { width: w, height: h, depth, pixels: out };
}
export function isFaithful(full, small) {
  const { width, height, depth } = full, wide = small.width, high = small.height;
  let near = 0, seen = 0;
  for (let y = 0; y < height; y += 3) for (let x = 0; x < width; x += 3) {
    const a = (y * width + x) * depth, b = (Math.floor((y * high) / height) * wide + Math.floor((x * wide) / width)) * depth;
    let worst = 0;
    for (let c = 0; c < depth; c++) worst = Math.max(worst, Math.abs(full.pixels[a + c] - small.pixels[b + c]));
    seen++; if (worst <= PREVIEW_STEPS) near++;
  }
  return near >= seen * PREVIEW_SHARE;
}

const writePam = ({ width, height, depth, pixels }) => Buffer.concat([Buffer.from(`P7\nWIDTH ${width}\nHEIGHT ${height}\nDEPTH ${depth}\nMAXVAL 255\nTUPLTYPE ${depth === 4 ? "RGB_ALPHA" : "RGB"}\nENDHDR\n`), pixels]);

function tooled(work) {
  const dir = mkdtempSync(join(tmpdir(), "media-")), at = (name) => join(dir, name);
  const run = (tool, ...words) => execFileSync(process.env[tool.toUpperCase()] ?? tool, ["-quiet", ...words], { stdio: ["ignore", "ignore", "inherit"], timeout: 1200000 });
  const encode = (from, to, ...words) => { run("cwebp", "-mt", "-exact", "-metadata", "none", ...words, at(from), "-o", at(to)); const made = readFileSync(at(to)); if (kindOf(made) !== ".webp") throw new Error("cwebp wrote no picture"); return made; };
  const decode = (from) => { run("dwebp", "-pam", at(from), "-o", at("out.pam")); return readPam(readFileSync(at("out.pam"))); };
  const whole = (bytes) => { writeFileSync(at("in"), bytes); if (kindOf(bytes) === ".webp") writeFileSync(at("read.webp"), bytes); else encode("in", "read.webp", "-lossless", "-z", "0"); return decode("read.webp"); };
  const put = (name, picture) => writeFileSync(at(name), writePam(picture));
  try { return work({ encode, decode, whole, put }); } finally { rmSync(dir, { recursive: true, force: true }); }
}
const wayOf = ({ kind, normal }) => (kind === "colour" ? "colour" : normal ? "normal" : "plain");

export function smaller(bytes, { kind, halve, normal }) {
  const type = kindOf(bytes), own = { bytes, extension: null, how: "asis", size: "" };
  if (kind === "file" || ![".png", ".webp", ".jpg"].includes(type)) return own;
  return tooled(({ encode, decode, whole: read, put }) => {
    const whole = read(bytes), { width, height } = whole, plain = type === ".png" && pngFacts(bytes).plain, half = plain && halve && Math.max(width, height) > SIDE, want = half ? shrink(whole, Math.round(width / 2), Math.round(height / 2), wayOf({ kind, normal })) : whole;
    let best = own;
    if (plain && Math.max(want.width, want.height) <= WEBP_SIDE) {
      put("want.pam", want);
      const exact = encode("want.pam", "exact.webp", "-lossless", "-z", "6");
      if (half || exact.length < bytes.length) best = { bytes: exact, extension: ".webp", how: "exact" };
      if (kind === "colour") for (const quality of [90, 95]) {
        const fine = encode("want.pam", "fine.webp", "-q", String(quality), "-m", "6", "-sharp_yuv", "-alpha_q", "100");
        if (fine.length > best.bytes.length * 0.8) break;
        if (looksSame(want, decode("fine.webp"))) { best = { bytes: fine, extension: ".webp", how: `q${quality}` }; break; }
      }
      if (kind === "colour" && !best.how.startsWith("q")) for (const level of NEAR_LEVELS) {
        const near = encode("want.pam", "near.webp", "-near_lossless", String(level), "-m", "6", "-q", "100");
        if (near.length <= best.bytes.length * NEAR_WORTH && looksSame(want, decode("near.webp"))) { best = { bytes: near, extension: ".webp", how: `n${level}` }; break; }
      }
      if ((kind === "colour" || normal) && !/^[qn]/.test(best.how) && best.bytes.length > ROUND_FROM) {
        put("round.pam", rounded(want));
        const round = encode("round.pam", "round.webp", "-lossless", "-z", "6");
        if (round.length <= best.bytes.length * NEAR_WORTH) best = { bytes: round, extension: ".webp", how: `r${ROUND_STEP}` };
      }
    }
    const { width: w, height: h } = best === own ? whole : want, size = half ? `${width}x${height}to${w}x${h}` : `${w}x${h}`;
    return { ...best, size };
  });
}

export function previewsOf(bytes, about) {
  if (about.kind === "file" || bytes.length <= PREVIEW_FROM || ![".png", ".webp", ".jpg"].includes(kindOf(bytes))) return null;
  return tooled(({ encode, whole: read, put }) => {
    const whole = read(bytes), { width, height } = whole, longest = Math.max(width, height);
    if (longest <= PREVIEW_SIDE) return null;
    const sizeAt = ([area, side]) => { const share = Math.min(1, Math.max(side / longest, about.halve ? 0 : Math.sqrt(Math.min(1 / PREVIEW_PART, area / (width * height))))); return [Math.max(1, Math.round(width * share)), Math.max(1, Math.round(height * share))]; };
    const how = about.halve ? wayOf(about) : "pick", shrunk = new Map();
    const shrunkTo = ([w, h]) => shrunk.get(`${w}x${h}`) ?? shrunk.set(`${w}x${h}`, shrink(whole, w, h, how)).get(`${w}x${h}`);
    if (!about.halve && !isFaithful(whole, shrunkTo(sizeAt([0, PREVIEW_SIDE])))) return bytes.length > LATE_FROM ? { late: true } : null;
    const made = new Map(), encoded = (size) => { const key = size.join("x"); if (!made.has(key)) { put("small.pam", shrunkTo(size)); made.set(key, encode("small.pam", "small.webp", ...(about.kind === "colour" ? ["-q", "80", "-m", "6", "-alpha_q", "100"] : ["-lossless", "-z", "6"]))); } return made.get(key); };
    return { wide: width, high: height, rungs: PREVIEW_RUNGS.map((rung) => encoded(sizeAt(rung))) };
  });
}

export function rungOf(sheets, others, budget = FIRST_PICTURES) {
  const fits = (rung) => sheets.reduce((sum, one) => sum + one.rungs[rung].length, others) <= budget;
  const rung = PREVIEW_RUNGS.findIndex((_, i) => fits(i));
  return rung < 0 ? PREVIEW_RUNGS.length - 1 : rung;
}

const carriedAs = (path, bytes) => (/\.(m?js|json|wasm|html|css|svg|wgsl|txt)$/.test(path) ? gzipSync(bytes, { level: 6 }).length : bytes.length);
export function loadOf({ code, media }, bytesOf, sizes = new Map()) {
  const load = { engine: null, page: 0, code: {}, media: {} };
  for (const path of new Set(code)) {
    const said = bytesOf(path);
    if (said === null) continue;
    const bytes = Buffer.from(said), packed = carriedAs(path, bytes);
    if (path.endsWith(".wasm")) load.engine = { at: path, packed, whole: bytes.length }; else if (/\.m?js$/.test(path)) load.code[path] = packed; else load.page += packed;
  }
  for (const path of new Set(media)) {
    const said = sizes.has(path) ? null : bytesOf(path), size = sizes.get(path) ?? (said === null ? 0 : carriedAs(path, Buffer.from(said)));
    if (size > 0) load.media[path] = size;
  }
  return load;
}
const sumOf = (sizes) => Object.values(sizes).reduce((sum, size) => sum + size, 0);
export const loadSums = ({ engine, page, code, media }) => ({ code: page + (engine?.packed ?? 0) + sumOf(code), media: sumOf(media) });
export const loadText = (load) => `export default ${JSON.stringify(load, null, 1)};\n`;

export function weigh(root, { code, media }, sizes = new Map()) {
  const carried = (path) => (sizes.has(path) ? sizes.get(path) : carriedAs(path, readFileSync(join(root, path))));
  const total = (paths) => [...new Set(paths)].reduce((sum, path) => sum + (sizes.has(path) || existsSync(join(root, path)) ? carried(path) : 0), 0);
  return { code: total(code), media: total(media) };
}

class Kept {
  constructor({ api, repository, token, commit }) { this.root = `${api}/repos/${repository}`; this.token = token; this.commit = commit; this.assets = new Map(); this.open = Boolean(repository && token); }
  async say(path, { method = "GET", body, type = "application/json", accept = "application/vnd.github+json" } = {}) {
    return ask(/^https?:/.test(path) ? path : this.root + path, { method, body, headers: { authorization: `Bearer ${this.token}`, accept, "x-github-api-version": "2022-11-28", ...(body ? { "content-type": type } : {}) } });
  }
  async read() {
    if (!this.open) return;
    let answer = await this.say(`/releases/tags/${TAG}`);
    if (answer.status === 404) answer = await this.say("/releases", { method: "POST", body: JSON.stringify({ tag_name: TAG, target_commitish: this.commit || undefined, name: "Media", body: "The large files of this site, checked and made smaller. The pages workflow lays them into the site, so a deploy does not ask their first source again.", prerelease: true, make_latest: "false" }) });
    if (answer.status !== 200 && answer.status !== 201) { this.open = false; console.log(`::warning::the release ${TAG} cannot be used (HTTP ${answer.status}), so nothing is kept for the next deploy`); return; }
    const release = JSON.parse(answer.bytes.toString("utf8"));
    this.upload = release.upload_url.replace(/\{.*$/, "");
    for (let page = 1; ; page++) {
      const said = await this.say(`/releases/${release.id}/assets?per_page=100&page=${page}`);
      if (said.status !== 200) throw new Error(`the release ${TAG} did not list its files (HTTP ${said.status})`);
      const list = JSON.parse(said.bytes.toString("utf8"));
      for (const one of list) if (one.state === "uploaded") this.assets.set(one.name.split(".")[0], one); else await this.say(`/releases/assets/${one.id}`, { method: "DELETE" });
      if (list.length < 100) break;
    }
  }
  async take(key) {
    const one = this.assets.get(key);
    if (!one) return null;
    const answer = await this.say(`/releases/assets/${one.id}`, { accept: "application/octet-stream" }), [, digest, size, how, extension] = one.name.split(".");
    if (answer.status !== 200 || sha(answer.bytes).slice(0, 32) !== digest) { console.log(`::warning::${one.name} of the release ${TAG} is damaged and is fetched again`); await this.say(`/releases/assets/${one.id}`, { method: "DELETE" }); return null; }
    return { bytes: answer.bytes, extension: `.${extension}`, how, size: size === "0" ? "" : size };
  }
  async put(key, made, extension) {
    if (!this.open) return;
    const name = [key, sha(made.bytes).slice(0, 32), made.size || "0", made.how, extension.slice(1)].join(".");
    const answer = await this.say(`${this.upload}?name=${name}`, { method: "POST", body: made.bytes, type: TYPES[extension] ?? "application/octet-stream" });
    if (answer.status !== 201) console.log(`::warning::${name} was not kept in the release ${TAG} (HTTP ${answer.status})`);
  }
}

const mb = (bytes) => `${(bytes / 1e6).toFixed(2)} MB`;
const words = ({ how, size }) => { const [was, now] = (size ?? "").split("to"), kept = how === "asis" ? "as it is" : how === "exact" ? "lossless WebP" : how.startsWith("n") ? "near-lossless WebP" : how.startsWith("r") ? "lossless WebP of colours rounded by up to 2 of 255, alpha untouched" : `WebP of quality ${how.slice(1)}`; return now ? `halved from ${was} to ${now}, ${kept}` : kept; };

async function fetchOne(one) {
  const answer = await ask(one.from, { headers: { "accept-encoding": "identity" } });
  if ([204, 404, 410].includes(answer.status) || (answer.status === 200 && answer.bytes.length === 0)) { if (one.optional) return null; throw new Error("its source has no such file"); }
  if (answer.status !== 200) throw new Error(`HTTP ${answer.status}`);
  if (/text\/html/.test(answer.headers.get("content-type") ?? "")) throw new Error("its source answered with a page");
  const length = Number(answer.headers.get("content-length"));
  if (length > 0 && !answer.headers.get("content-encoding") && length !== answer.bytes.length) throw new Error("cut short");
  if (one.bytes !== null && one.bytes !== answer.bytes.length) throw new Error(`${answer.bytes.length} bytes came, ${one.bytes} were expected`);
  if (one.sha256 && sha(answer.bytes) !== one.sha256) throw new Error("its bytes are not the ones the site was made with");
  const wants = extname(one.at), is = kindOf(answer.bytes), picture = /^\.(png|jpe?g|webp)$/;
  if ((picture.test(wants) && !picture.test(is)) || (wants === ".glb" && is !== ".glb")) throw new Error(`it is not a ${wants.slice(1)} file`);
  return answer.bytes;
}

const COLOUR_MAPS = /^(basecolor|albedo|diffuse|colou?r|emissive)$/i;
export const mapUse = (key) => ({ kind: COLOUR_MAPS.test(key) ? "colour" : "data", halve: true, normal: /^norma?l/i.test(key) });

export async function publish(root, about) {
  const said = JSON.parse(readFileSync(join(root, "media.json"), "utf8")), kept = new Kept(about), moved = new Map(), previews = {}, laidAs = new Map(), faults = [], lines = [], waiting = [...said.files];
  await kept.read();
  const sets = new Set(said.sets), brought = new Map(), usedFirst = new Set(said.first.media), added = {};
  for (let i = waiting.length - 1; i >= 0; i--) {
    const one = waiting[i];
    if (one.kind !== "set") continue;
    waiting.splice(i, 1);
    try {
      const key = `${sha(JSON.stringify([RULES, one.from, "set"])).slice(0, 32)}`, was = await kept.take(key), bytes = was?.bytes ?? (await fetchOne(one));
      if (!bytes) { console.log(`${one.at}: no such file, and none is needed`); continue; }
      const set = JSON.parse(bytes.toString("utf8"));
      if (!was) await kept.put(key, { bytes, how: "asis", size: "" }, ".json");
      for (const [name, at] of Object.entries(set.maps ?? {})) {
        if (typeof at !== "string") continue;
        const from = at.startsWith("cdn/") ? new URL(at, one.from.slice(0, one.from.indexOf("cdn/"))).href : at;
        if (!/^https:\/\//.test(from)) throw new Error(`its map ${name} lies nowhere`);
        const to = `media/${sha(from).slice(0, 24)}${extname(new URL(from).pathname).toLowerCase() || ".bin"}`, use = mapUse(name), here = brought.get(to);
        if (here) { here.names.push(`${one.names[0]} ${name}`); if (use.kind === "data") here.kind = "data"; here.normal ||= use.normal; }
        else { const made = { names: [`${one.names[0]} ${name}`], at: to, from, bytes: null, ...use }; brought.set(to, made); waiting.push(made); }
        set.maps[name] = added[to] = to;
        if (usedFirst.has(one.at)) usedFirst.add(to);
      }
      mkdirSync(dirname(join(root, one.at)), { recursive: true });
      writeFileSync(join(root, one.at), JSON.stringify(set));
      sets.add(one.at); added[one.names[0]] = one.at;
    } catch (error) { faults.push(one); console.log(`::error::${one.names[0]}: ${error.message} (${one.from})`); }
  }
  said.sets = [...sets].sort(); said.first.media = [...usedFirst];
  let bytesThen = 0, bytesNow = 0;
  const work = async () => { for (let one; (one = waiting.shift()); ) {
    const key = sha(JSON.stringify([RULES, one.from, one.bytes, one.sha256 ?? "", one.kind, one.halve, one.normal ?? false, ...(one.kind === "colour" && !one.halve ? ["cells"] : []), ...(one.halve ? [] : ["faithful"])])).slice(0, 32), own = extname(one.at);
    try {
      let made = await kept.take(key), extension = made?.extension;
      if (made) made.how = made.how.replace(/-small$/, "");
      const from = made ? "the release" : "its source";
      if (!made) { const bytes = await fetchOne(one); if (!bytes) { console.log(`${one.at}: no such file, and none is needed`); continue; } made = smaller(bytes, one); extension = made.extension ?? own; await kept.put(key, made, extension); }
      const at = `media/${sha(made.bytes).slice(0, 24)}${extension}`;
      mkdirSync(dirname(join(root, at)), { recursive: true });
      writeFileSync(join(root, at), made.bytes);
      moved.set(one.at, at);
      if (!laidAs.has(at) || !one.halve) laidAs.set(at, one);
      if (one.optional) for (const name of one.names) added[name] = at;
      bytesThen += one.bytes ?? made.bytes.length; bytesNow += made.bytes.length;
      lines.push(`- \`${one.names[0]}\` ${words(made)}: ${one.bytes ? `${mb(one.bytes)}, now ` : ""}${mb(made.bytes.length)}`);
      console.log(`${one.at} from ${from}: ${words(made)}, ${mb(made.bytes.length)}`);
    } catch (error) { faults.push(one); console.log(`::error::${one.names[0]}: ${error.message} (${one.from})`); }
  } };
  await Promise.all([work(), work()]);
  if (faults.length) throw new Error(`${faults.length} of ${said.files.length} files are not there, so the site is not deployed`);
  const startsWith = new Set(said.first.media.map((at) => moved.get(at) ?? at)), sheets = [];
  for (const [at, one] of laidAs) {
    const bytes = readFileSync(join(root, at)), made = previewsOf(bytes, one);
    if (made?.late) previews[at] = { late: true, bytes: bytes.length };
    else if (made) sheets.push({ at, one, bytes: bytes.length, ...made });
  }
  const sheeted = new Set(sheets.map((sheet) => sheet.at)), others = [...startsWith].filter((at) => isPicture(at) && !sheeted.has(at) && !previews[at]?.late && existsSync(join(root, at))).reduce((sum, at) => sum + readFileSync(join(root, at)).length, 0);
  const shownFirst = sheets.filter((sheet) => startsWith.has(sheet.at)), rung = rungOf(shownFirst, others);
  for (const sheet of sheets) {
    const preview = sheet.rungs[rung], small = `media/${sha(preview).slice(0, 24)}.webp`;
    writeFileSync(join(root, small), preview);
    previews[sheet.at] = { at: small, wide: sheet.wide, high: sheet.high, bytes: sheet.bytes, ...(sheet.one.halve ? {} : { cells: true }) };
    lines.push(`- \`${sheet.one.names[0]}\` preview ${mb(preview.length)}`);
  }
  for (const [at, one] of Object.entries(previews)) if (one.late) lines.push(`- \`${laidAs.get(at).names[0]}\` has no preview and comes after everything else`);
  const firstPictures = shownFirst.reduce((sum, sheet) => sum + sheet.rungs[rung].length, others);
  if (firstPictures > FIRST_PICTURES) console.log(`::warning::the pictures a player loads before the first frame are ${mb(firstPictures)}, over the budget of ${mb(FIRST_PICTURES)}`);
  const list = join(root, "game/media.mjs"), before = readFileSync(list, "utf8"), media = JSON.parse(before.slice(before.indexOf("{"), before.lastIndexOf("}") + 1));
  writeFileSync(list, `export default ${JSON.stringify({ ...media, ...added }, null, 1)};\n`);
  const renamed = (path) => readFileSync(join(root, path), "utf8").replace(/media\/[0-9a-f]{24}\.\w+/g, (at) => moved.get(at) ?? at);
  said.sets = said.sets.map((path) => { const text = renamed(path), at = `media/${sha(text).slice(0, 24)}.json`; writeFileSync(join(root, at), text); moved.set(path, at); return at; });
  for (const path of ["game/media.mjs", "index.html"]) writeFileSync(join(root, path), renamed(path));
  if (existsSync(join(root, "game/site.mjs"))) writeFileSync(join(root, "game/site.mjs"), renamed("game/site.mjs").replace("lasting: false, media, previews", "lasting: true, media, previews"));
  writeFileSync(join(root, "game/previews.mjs"), `export default ${JSON.stringify(Object.fromEntries(Object.entries(previews).sort(([a], [b]) => (a < b ? -1 : 1))), null, 1)};\n`);
  const laid = new Set([...moved.values(), ...Object.values(previews).flatMap((one) => one.at ?? [])]);
  for (const at of moved.keys()) if (!laid.has(at)) rmSync(join(root, at), { force: true });
  const now = (at) => moved.get(at) ?? at, all = [...new Set([...Object.values({ ...media, ...added }), ...said.sets.flatMap((set) => Object.values(JSON.parse(readFileSync(join(root, set), "utf8")).maps ?? {}))].map(now))], first = [...new Set(said.first.media.map(now))];
  writeFileSync(join(root, "media.json"), JSON.stringify({ ...said, standIns: [], first: { ...said.first, media: first } }, null, 1) + "\n");
  const load = loadOf({ code: said.first.code, media: first }, (path) => (existsSync(join(root, path)) ? readFileSync(join(root, path)) : null)), start = loadSums(load);
  if (existsSync(join(root, "game/load.mjs"))) writeFileSync(join(root, "game/load.mjs"), loadText({ ...load, ...(said.first.pack ? { pack: said.first.pack } : {}) }));
  const whole = weigh(root, { code: said.first.code, media: [...all, ...Object.values(previews).flatMap((one) => one.at ?? [])] });
  const text = `## Files fetched when this was published\n\n${moved.size} files, ${mb(bytesThen)} at their source, ${mb(bytesNow)} here.\n\nA player loads ${mb(start.code + start.media)} before the first frame: ${mb(start.code)} of code and engine (compressed) and ${mb(start.media)} of full pictures and other media that files loaded at the start name. The previews shown for pictures asked for later are ${mb(firstPictures)} for those files, against a budget of ${mb(FIRST_PICTURES)}. With every medium of the site it is ${mb(whole.code + whole.media)}.\n\n${lines.sort().join("\n")}\n`;
  console.log(text.split("\n")[4]);
  if (existsSync(join(root, "CONVERSION.md"))) appendFileSync(join(root, "CONVERSION.md"), `\n${text}`);
  return { text, moved, previews, bytesNow, start, whole };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const env = process.env;
  try { const { text } = await publish(resolve(process.argv[2] ?? "."), { api: env.GITHUB_API_URL ?? "https://api.github.com", repository: env.GITHUB_REPOSITORY, token: env.GITHUB_TOKEN, commit: env.GITHUB_SHA }); if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, text); } catch (error) { console.log(`::error::${error.message}`); process.exitCode = 1; }
}
