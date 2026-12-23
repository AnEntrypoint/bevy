import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const RULES = "1", TAG = "media", SIDE = 2048, WEBP_SIDE = 16383, CLOSE_DB = 40, FAR_STEPS = 24, FAR_SHARE = 0.0005;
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

export function smaller(bytes, { kind, halve }) {
  const own = { bytes, extension: null, how: "asis", what: "as it is" };
  if (kind === "file" || kindOf(bytes) !== ".png") return own;
  const { width, height, plain } = pngFacts(bytes), half = halve && Math.max(width, height) > SIDE, w = half ? Math.round(width / 2) : width, h = half ? Math.round(height / 2) : height;
  if (!plain || Math.max(w, h) > WEBP_SIDE) return own;
  const dir = mkdtempSync(join(tmpdir(), "media-")), at = (name) => join(dir, name), size = half ? `${width}x${height}to${w}x${h}` : `${width}x${height}`;
  const run = (tool, ...words) => execFileSync(process.env[tool.toUpperCase()] ?? tool, words, { stdio: ["ignore", "ignore", "inherit"], timeout: 1200000 });
  try {
    writeFileSync(at("in.png"), bytes);
    const common = ["-quiet", "-mt", "-exact", "-metadata", "none", ...(half ? ["-resize", String(w), String(h)] : [])];
    run("cwebp", ...common, "-lossless", "-z", "6", at("in.png"), "-o", at("exact.webp"));
    const exact = readFileSync(at("exact.webp"));
    if (kindOf(exact) !== ".webp") throw new Error("cwebp wrote no picture");
    let best = half || exact.length < bytes.length ? { bytes: exact, extension: ".webp", how: "exact", what: "lossless" } : own;
    if (kind === "colour") {
      run("dwebp", "-quiet", "-pam", at("exact.webp"), "-o", at("exact.pam"));
      const want = readPam(readFileSync(at("exact.pam")));
      for (const quality of [90, 95]) {
        run("cwebp", ...common, "-q", String(quality), "-m", "6", "-sharp_yuv", "-alpha_q", "100", at("in.png"), "-o", at("fine.webp"));
        const fine = readFileSync(at("fine.webp"));
        if (fine.length > best.bytes.length * 0.8) break;
        run("dwebp", "-quiet", "-pam", at("fine.webp"), "-o", at("fine.pam"));
        if (looksSame(want, readPam(readFileSync(at("fine.pam"))))) { best = { bytes: fine, extension: ".webp", how: `q${quality}`, what: `quality ${quality}` }; break; }
      }
    }
    return { ...best, size, half };
  } finally { rmSync(dir, { recursive: true, force: true }); }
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

export async function publish(root, about) {
  const said = JSON.parse(readFileSync(join(root, "media.json"), "utf8")), kept = new Kept(about), moved = new Map(), added = {}, faults = [], lines = [], waiting = [...said.files];
  await kept.read();
  let bytesThen = 0, bytesNow = 0;
  const work = async () => { for (let one; (one = waiting.shift()); ) {
    const key = sha(JSON.stringify([RULES, one.from, one.bytes, one.sha256 ?? "", one.kind, one.halve])).slice(0, 32), own = extname(one.at);
    try {
      let made = await kept.take(key), extension = made?.extension;
      const from = made ? "the release" : "its source";
      if (!made) { const bytes = await fetchOne(one); if (!bytes) { console.log(`${one.at}: no such file, and none is needed`); continue; } made = smaller(bytes, one); extension = made.extension ?? own; await kept.put(key, made, extension); }
      const at = `media/${sha(made.bytes).slice(0, 24)}${extension}`;
      mkdirSync(dirname(join(root, at)), { recursive: true });
      writeFileSync(join(root, at), made.bytes);
      moved.set(one.at, at);
      if (one.optional) for (const name of one.names) added[name] = at;
      bytesThen += one.bytes ?? made.bytes.length; bytesNow += made.bytes.length;
      lines.push(`- \`${one.names[0]}\` ${words(made)}: ${one.bytes ? `${mb(one.bytes)}, now ` : ""}${mb(made.bytes.length)}`);
      console.log(`${one.at} from ${from}: ${words(made)}, ${mb(made.bytes.length)}`);
    } catch (error) { faults.push(one); console.log(`::error::${one.names[0]}: ${error.message} (${one.from})`); }
  } };
  await Promise.all([work(), work()]);
  if (faults.length) throw new Error(`${faults.length} of ${said.files.length} files are not there, so the site is not deployed`);
  const list = join(root, "game/media.mjs"), before = readFileSync(list, "utf8"), media = JSON.parse(before.slice(before.indexOf("{"), before.lastIndexOf("}") + 1));
  writeFileSync(list, `export default ${JSON.stringify({ ...media, ...added }, null, 1)};\n`);
  for (const path of ["game/media.mjs", "index.html", ...said.sets]) { const text = readFileSync(join(root, path), "utf8"); writeFileSync(join(root, path), text.replace(/media\/[0-9a-f]{24}\.\w+/g, (at) => moved.get(at) ?? at)); }
  const laid = new Set(moved.values());
  for (const at of moved.keys()) if (!laid.has(at)) rmSync(join(root, at), { force: true });
  const text = `## Files fetched when this was published\n\n${lines.length} files, ${mb(bytesThen)} at their source, ${mb(bytesNow)} here.\n\n${lines.sort().join("\n")}\n`;
  if (existsSync(join(root, "CONVERSION.md"))) appendFileSync(join(root, "CONVERSION.md"), `\n${text}`);
  return { text, moved, bytesNow };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const env = process.env;
  try { const { text } = await publish(resolve(process.argv[2] ?? "."), { api: env.GITHUB_API_URL ?? "https://api.github.com", repository: env.GITHUB_REPOSITORY, token: env.GITHUB_TOKEN, commit: env.GITHUB_SHA }); if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, text); } catch (error) { console.log(`::error::${error.message}`); process.exitCode = 1; }
}
