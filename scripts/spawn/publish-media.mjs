import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const RULES = "2", TAG = "media", SIDE = 2048, WEBP_SIDE = 16383, CLOSE_DB = 40, FAR_STEPS = 24, FAR_SHARE = 0.0005, PREVIEW_FROM = 300000, PREVIEW_SIDE = 256, PREVIEW_STEPS = 32, PREVIEW_SHARE = 0.5;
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

export function shrink({ width, height, depth, pixels }, w, h, how) {
  const out = Buffer.alloc(w * h * depth), sum = new Float64Array(4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const to = (y * w + x) * depth;
    if (how === "pick") { const at = (Math.floor(((y + 0.5) * height) / h) * width + Math.floor(((x + 0.5) * width) / w)) * depth; pixels.copy(out, to, at, at + depth); continue; }
    const x0 = Math.floor((x * width) / w), x1 = Math.ceil(((x + 1) * width) / w), y0 = Math.floor((y * height) / h), y1 = Math.ceil(((y + 1) * height) / h);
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

export function smaller(bytes, { kind, halve, normal }) {
  const type = kindOf(bytes), own = { bytes, extension: null, how: "asis", size: "", preview: null };
  if (kind === "file" || ![".png", ".webp", ".jpg"].includes(type)) return own;
  const dir = mkdtempSync(join(tmpdir(), "media-")), at = (name) => join(dir, name), way = kind === "colour" ? "colour" : normal ? "normal" : "plain";
  const run = (tool, ...words) => execFileSync(process.env[tool.toUpperCase()] ?? tool, ["-quiet", ...words], { stdio: ["ignore", "ignore", "inherit"], timeout: 1200000 });
  const encode = (from, to, ...words) => { run("cwebp", "-mt", "-exact", "-metadata", "none", ...words, at(from), "-o", at(to)); const made = readFileSync(at(to)); if (kindOf(made) !== ".webp") throw new Error("cwebp wrote no picture"); return made; };
  const decode = (from) => { run("dwebp", "-pam", at(from), "-o", at("out.pam")); return readPam(readFileSync(at("out.pam"))); };
  try {
    writeFileSync(at("in"), bytes);
    if (type === ".webp") writeFileSync(at("read.webp"), bytes); else encode("in", "read.webp", "-lossless", "-z", "0");
    const whole = decode("read.webp"), { width, height } = whole, plain = type === ".png" && pngFacts(bytes).plain, half = plain && halve && Math.max(width, height) > SIDE, want = half ? shrink(whole, Math.round(width / 2), Math.round(height / 2), way) : whole;
    let best = own;
    if (plain && Math.max(want.width, want.height) <= WEBP_SIDE) {
      writeFileSync(at("want.pam"), writePam(want));
      const exact = encode("want.pam", "exact.webp", "-lossless", "-z", "6");
      if (half || exact.length < bytes.length) best = { bytes: exact, extension: ".webp", how: "exact" };
      if (kind === "colour") for (const quality of [90, 95]) {
        const fine = encode("want.pam", "fine.webp", "-q", String(quality), "-m", "6", "-sharp_yuv", "-alpha_q", "100");
        if (fine.length > best.bytes.length * 0.8) break;
        if (looksSame(want, decode("fine.webp"))) { best = { bytes: fine, extension: ".webp", how: `q${quality}` }; break; }
      }
    }
    const { width: w, height: h } = best === own ? whole : want, size = half ? `${width}x${height}to${w}x${h}` : `${w}x${h}`;
    let preview = null;
    if (best.bytes.length > PREVIEW_FROM && Math.max(w, h) > PREVIEW_SIDE) {
      const share = PREVIEW_SIDE / Math.max(w, h);
      const small = shrink(whole, Math.max(1, Math.round(w * share)), Math.max(1, Math.round(h * share)), halve ? way : "pick");
      if (halve || isFaithful(whole, small)) {
        writeFileSync(at("small.pam"), writePam(small));
        preview = encode("small.pam", "small.webp", ...(kind === "colour" ? ["-q", "80", "-m", "6", "-alpha_q", "100"] : ["-lossless", "-z", "6"]));
      }
    }
    return { ...best, size, preview };
  } finally { rmSync(dir, { recursive: true, force: true }); }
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
const words = ({ how, size }) => { const [was, now] = (size ?? "").split("to"), kept = how === "asis" ? "as it is" : how === "exact" ? "lossless WebP" : `WebP of quality ${how.slice(1)}`; return now ? `halved from ${was} to ${now}, ${kept}` : kept; };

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
  const said = JSON.parse(readFileSync(join(root, "media.json"), "utf8")), kept = new Kept(about), moved = new Map(), previews = {}, faults = [], lines = [], waiting = [...said.files];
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
      if (made?.how.endsWith("-small")) { const small = await kept.take(`${key}-small`); if (small) made = { ...made, how: made.how.slice(0, -6), preview: small.bytes }; else made = null; }
      const from = made ? "the release" : "its source";
      if (!made) { const bytes = await fetchOne(one); if (!bytes) { console.log(`${one.at}: no such file, and none is needed`); continue; } made = smaller(bytes, one); extension = made.extension ?? own; if (made.preview) await kept.put(`${key}-small`, { bytes: made.preview, how: "preview", size: "" }, ".webp"); await kept.put(key, made.preview ? { ...made, how: `${made.how}-small` } : made, extension); }
      const at = `media/${sha(made.bytes).slice(0, 24)}${extension}`;
      mkdirSync(dirname(join(root, at)), { recursive: true });
      writeFileSync(join(root, at), made.bytes);
      moved.set(one.at, at);
      if (made.preview) {
        const small = `media/${sha(made.preview).slice(0, 24)}.webp`, [wide, high] = made.size.split("to").at(-1).split("x").map(Number);
        writeFileSync(join(root, small), made.preview);
        previews[at] = { at: small, wide, high, ...(one.halve ? {} : { cells: true }) };
      }
      if (one.optional) for (const name of one.names) added[name] = at;
      bytesThen += one.bytes ?? made.bytes.length; bytesNow += made.bytes.length;
      lines.push(`- \`${one.names[0]}\` ${words(made)}: ${one.bytes ? `${mb(one.bytes)}, now ` : ""}${mb(made.bytes.length)}${made.preview ? `, preview ${mb(made.preview.length)}` : ""}`);
      console.log(`${one.at} from ${from}: ${words(made)}, ${mb(made.bytes.length)}`);
    } catch (error) { faults.push(one); console.log(`::error::${one.names[0]}: ${error.message} (${one.from})`); }
  } };
  await Promise.all([work(), work()]);
  if (faults.length) throw new Error(`${faults.length} of ${said.files.length} files are not there, so the site is not deployed`);
  const list = join(root, "game/media.mjs"), before = readFileSync(list, "utf8"), media = JSON.parse(before.slice(before.indexOf("{"), before.lastIndexOf("}") + 1));
  writeFileSync(list, `export default ${JSON.stringify({ ...media, ...added }, null, 1)};\n`);
  const renamed = (path) => readFileSync(join(root, path), "utf8").replace(/media\/[0-9a-f]{24}\.\w+/g, (at) => moved.get(at) ?? at);
  said.sets = said.sets.map((path) => { const text = renamed(path), at = `media/${sha(text).slice(0, 24)}.json`; writeFileSync(join(root, at), text); moved.set(path, at); return at; });
  for (const path of ["game/media.mjs", "index.html"]) writeFileSync(join(root, path), renamed(path));
  if (existsSync(join(root, "game/site.mjs"))) writeFileSync(join(root, "game/site.mjs"), renamed("game/site.mjs").replace("lasting: false, media, previews", "lasting: true, media, previews"));
  writeFileSync(join(root, "game/previews.mjs"), `export default ${JSON.stringify(Object.fromEntries(Object.entries(previews).sort(([a], [b]) => (a < b ? -1 : 1))), null, 1)};\n`);
  const laid = new Set(moved.values());
  for (const at of moved.keys()) if (!laid.has(at)) rmSync(join(root, at), { force: true });
  const now = (at) => moved.get(at) ?? at, all = [...new Set([...Object.values({ ...media, ...added }), ...said.sets.flatMap((set) => Object.values(JSON.parse(readFileSync(join(root, set), "utf8")).maps ?? {}))].map(now))], first = [...new Set(said.first.media.map(now))];
  writeFileSync(join(root, "media.json"), JSON.stringify({ ...said, standIns: [], first: { ...said.first, media: first } }, null, 1) + "\n");
  const load = loadOf({ code: said.first.code, media: first.map((at) => previews[at]?.at ?? at) }, (path) => (existsSync(join(root, path)) ? readFileSync(join(root, path)) : null)), start = loadSums(load);
  if (existsSync(join(root, "game/load.mjs"))) writeFileSync(join(root, "game/load.mjs"), loadText(load));
  const whole = weigh(root, { code: said.first.code, media: [...all, ...Object.values(previews).map((one) => one.at)] }), used = weigh(root, { code: [], media: first });
  const text = `## Files fetched when this was published\n\n${lines.length} files, ${mb(bytesThen)} at their source, ${mb(bytesNow)} here.\n\nA player loads ${mb(start.code + start.media)} before the first frame: ${mb(start.code)} of code and engine (compressed) and ${mb(start.media)} of pictures and previews that files loaded at the start name. The full pictures behind those previews are ${mb(used.media)}. With every medium of the site it is ${mb(whole.code + whole.media)}.\n\n${lines.sort().join("\n")}\n`;
  console.log(text.split("\n")[4]);
  if (existsSync(join(root, "CONVERSION.md"))) appendFileSync(join(root, "CONVERSION.md"), `\n${text}`);
  return { text, moved, previews, bytesNow, start, whole };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const env = process.env;
  try { const { text } = await publish(resolve(process.argv[2] ?? "."), { api: env.GITHUB_API_URL ?? "https://api.github.com", repository: env.GITHUB_REPOSITORY, token: env.GITHUB_TOKEN, commit: env.GITHUB_SHA }); if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, text); } catch (error) { console.log(`::error::${error.message}`); process.exitCode = 1; }
}
