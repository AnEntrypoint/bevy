import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { basename, dirname, join, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { extensionOf, fetchAssets } from "./assets.mjs";
import { parse, walk } from "./ast.mjs";
import { literal } from "./literal.mjs";
import { sha } from "./net.mjs";
import { packOf } from "./pack.mjs";
import { loadOf, loadSums, loadText } from "./publish-media.mjs";
import { reportText } from "./report.mjs";
import { buildOf, ignoreList, publisher, readme, workflow, writeSite } from "./site.mjs";

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const mb = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;
const GLUE = "spawn/engine/spawn.js", ENGINE = "spawn/engine/spawn_bg.wasm", ASKED_LATE = /^(game\/world|shell|vendor)\/|^spawn\/core\/(sql|minds)\.mjs$/;
const MAIN = /<script type="module" src="([^"]+)"/g;
const saidIn = (page, rule) => [...page.matchAll(rule)].map(([, path]) => path);
const besides = (path, source) => (typeof source?.value === "string" && /^\.\.?\//.test(source.value) ? posix.normalize(posix.join(posix.dirname(path), source.value)) : null);
export function startingCode(files, eager) {
  const page = String(files.get("index.html") ?? ""), code = new Set(["index.html"]);
  const queue = [...saidIn(page, MAIN), ...eager];
  for (const path of saidIn(page, /<link rel="stylesheet" href="([^"]+)"/g)) if (files.has(path)) code.add(path);
  while (queue.length) {
    const path = queue.pop();
    if (code.has(path) || !files.has(path) || !/\.m?js$/.test(path)) continue;
    code.add(path);
    const text = String(files.get(path)), program = parse(text, path);
    for (const s of program.body) { const to = besides(path, s.source); if (to) queue.push(to); }
    if (/\bimport\s*\(/.test(text)) walk(program, (n) => { if (n.type !== "ImportExpression") return; const to = besides(path, n.source); if (to && !ASKED_LATE.test(to)) queue.push(to); });
  }
  if (code.has(GLUE) && files.has(ENGINE)) code.add(ENGINE);
  return [...code].sort();
}

const TABLES = ["game/site.mjs", "game/load.mjs", "game/media.mjs", "game/previews.mjs"];
const ROOM = ["shell/seat-key.mjs", "shell/net.mjs"], RELAYS = "vendor/nostr-tools/nostr.bundle.js";
function closure(files, starts) {
  const all = new Set(starts);
  for (const path of all) if (files.has(path)) for (const s of parse(String(files.get(path)), path).body) { const to = besides(path, s.source); if (to) all.add(to); }
  return all;
}
export function pageAhead(files, code) {
  const page = String(files.get("index.html") ?? ""), first = closure(files, saidIn(page, MAIN));
  const said = new Set(saidIn(page, /<link rel="modulepreload" href="([^"]+)"/g)), paths = [...new Set([...first, ...TABLES, ...code])].filter((path) => /\.m?js$/.test(path) && files.has(path) && !said.has(path)), here = new Set([...said, ...paths]);
  const room = [...closure(files, ROOM)].filter((path) => files.has(path) && !here.has(path)).map((path) => `<link rel="modulepreload" fetchpriority="low" href="${path}">\n`);
  if (files.has(RELAYS)) room.push(`<link rel="preload" as="script" fetchpriority="low" href="${RELAYS}">\n`);
  return page.replace("</head>", () => `${paths.map((path) => `<link rel="modulepreload" href="${path}">\n`).join("")}${room.join("")}</head>`);
}

export function packable(files, code) {
  const page = String(files.get("index.html") ?? ""), ahead = closure(files, [...saidIn(page, MAIN), ...TABLES]);
  return code.filter((path) => /\.(m?js|wasm)$/.test(path) && files.has(path) && !ahead.has(path));
}

export function firstFiles({ files, media, cover, eager, out, names }) {
  const early = new Set(eager), shown = new Set(cover ? [cover] : []);
  for (const [name, at] of names) if (early.has(at.path) && media[name] && /\.(png|jpe?g|webp|pbr\.json)$/.test(name)) { shown.add(media[name]); if (name.endsWith(".pbr.json")) for (const map of Object.values(JSON.parse(files.get(media[name]).toString()).maps ?? {})) shown.add(map); }
  return { code: startingCode(files, eager.map(out)), media: [...shown].sort() };
}


const git = (game, ...words) => { try { return execFileSync("git", ["-C", game, ...words], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim(); } catch { return ""; } };
export const originOf = (game) => { const url = git(game, "remote", "get-url", "origin").replace(/^https?:\/\/[^@/]*@/, "https://"); return url && `${url}\n${git(game, "rev-parse", "--show-prefix")}`; };

export function titleOf(folder) {
  const words = basename(resolve(folder)).split(/[-_.\s]+/).filter(Boolean);
  return words.map((word) => word[0].toUpperCase() + word.slice(1)).join(" ") || "Untitled";
}

export function accountOf(game) {
  const name = git(game, "remote", "get-url", "origin").match(/\/@([^/]+)\//)?.[1];
  return name && name.length > 3 ? new RegExp(name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi") : null;
}

const SITE = "game/site.mjs";
export function siteId(given, gameDir, outDir, name) {
  if (given) return given;
  const origin = originOf(gameDir);
  if (origin) return sha(origin).slice(0, 12);
  const path = join(outDir, SITE), before = existsSync(path) ? /id: ("(?:\\.|[^"\\])*"), build: "[^"]*", name: ("(?:\\.|[^"\\])*")/.exec(readFileSync(path, "utf8")) : null;
  if (before && JSON.parse(before[2]) === name) return JSON.parse(before[1]);
  return sha(name).slice(0, 12);
}

export async function laySite({ root, gameDir, outDir, said, say, game, world, page, engine, made, names, local, useOf, known, sidecars, maybe, gaps, isOwn, order, out, worldText, index, hosts, notes, counts }) {
  if (game.name === "Untitled") game.name = titleOf(outDir);
  const id = siteId(said.id, gameDir, outDir, game.name);
  const remote = said.media === "remote", assets = await fetchAssets(names.found, { cache: join(root, "target/spawn-assets"), offline: Boolean(said.offline), remote, useOf, known, sidecars, maybe, say });
  const files = new Map([...page, ...engine, ...made, ...assets.files]), media = { ...assets.media };
  const own = (path) => { const bytes = world.bytes(path), to = `media/${sha(bytes).slice(0, 24)}${extensionOf(path)}`; files.set(to, bytes); media[path] = to; };
  for (const set of assets.sets) for (const map of Object.values(JSON.parse(files.get(set).toString()).maps ?? {})) if (/^media\//.test(map)) media[map] = map;
  for (const path of local) own(path);
  let cover = "";
  if (game.cover) { if (!media[game.cover] && world.files.has(game.cover)) own(game.cover); cover = media[game.cover] ?? (/^https:\/\//.test(game.cover) ? game.cover : ""); }
  for (const f of assets.failed) gaps.push({ ...names.found.get(f.name.replace(/\.(rig|pbr\.json)$/, "")), ...names.found.get(f.name), what: `${f.name}: ${f.why}` });
  const missing = assets.missing.map((name) => ({ ...names.found.get(name), what: name }));
  for (const m of missing) if (!m.mention && isOwn(m.path)) gaps.push({ ...m, what: `${m.what}: the asset store has none` });
  files.set("game/media.mjs", `export default ${JSON.stringify(media, null, 1)};\n`);
  files.set("game/previews.mjs", `export default ${JSON.stringify(assets.previews, null, 1)};\n`);
  files.set("game/world.mjs", worldText({ media }));
  files.set("index.html", index(cover));
  const build = buildOf(files);
  files.set("game/site.mjs", `import media from "./media.mjs";
import previews from "./previews.mjs";
import load from "./load.mjs";
export default { id: ${JSON.stringify(id)}, build: ${JSON.stringify(build)}, name: ${JSON.stringify(game.name)}, description: ${JSON.stringify(game.description)}, settings: ${literal(game.settings)}, person: ${files.has("game/world/avatar/dice.js")}, lasting: ${assets.later.length === 0}, media, previews, load };
`);
  const maker = accountOf(gameDir);
  if (maker) {
    let hidden = 0;
    for (const [path, bytes] of files) if (/^(game\/|index\.html$)/.test(path) && /\.(m?js|json|ya?ml|txt|md|csv|html|css|scene|wgsl)$/.test(path)) { const text = String(bytes), bare = text.replace(maker, "maker"); if (bare !== text) { files.set(path, bare); hidden++; } }
    if (hidden) notes.push(`The account name of the game's maker stands as "maker" in ${hidden} files`);
    for (const list of [gaps, notes]) list.forEach((one, i) => { list[i] = typeof one === "string" ? one.replace(maker, "maker") : { ...one, what: one.what.replace(maker, "maker") }; });
  }
  files.set(".nojekyll", "");
  files.set(".github/workflows/pages.yml", workflow(assets.later.length > 0));
  const later = assets.later.map((f) => { const name = f.names[0].replace(/(\.rig|\.clip\.\d+| \S+)$/, ""); return { ...f, ...(names.found.get(name) ?? names.found.get(name.replace(/\.pbr\.json$/, ""))) }; });
  const first = firstFiles({ files, media, cover, eager: order, out, names: names.found }), sizes = new Map(later.filter((f) => f.bytes !== null).map((f) => [f.at, f.bytes]));
  files.set("game/load.mjs", "");
  const packed = files.get("index.html") && files.has("spawn/device/keeper.js") ? packOf(files, packable(files, first.code), join(root, "target/spawn-pack")) : null;
  if (packed) { for (const [path, bytes] of packed.files) files.set(path, bytes); files.set("spawn-sw.js", files.get("spawn/device/keeper.js")); }
  if (files.get("index.html")) files.set("index.html", pageAhead(files, packed ? [] : first.code));
  const load = loadOf({ ...first, media: first.media }, (path) => files.get(path) ?? null, sizes), sums = loadSums(load);
  files.set("game/load.mjs", loadText({ ...loadOf({ code: first.code, media: Object.keys(load.media) }, (path) => files.get(path) ?? null, new Map()), ...(packed ? { pack: packed.pack } : {}) }));
  if (later.length) for (const [path, text] of publisher(root, { ...assets, first: { ...first, ...(packed ? { pack: packed.pack } : {}) } })) files.set(path, text);
  const ignored = ignoreList(assets.later);
  if (ignored) files.set(".gitignore", ignored);
  files.set("README.md", readme(game));
  if (said["without-engine"]) notes.push("Written without the engine: the page does not start.");
  files.set("CONVERSION.md", reportText({ game, gaps, hosts, missing, later, open: names.open.map((o) => ({ path: o.path, line: o.line, what: `\`${o.text.slice(0, 160).replace(/`/g, "'")}\`` })), notes, counts: { ...counts, "files in the site": files.size + 1, assets: Object.keys(media).length, build } }));
  const wrote = writeSite(outDir, files);
  say(`before the first frame a player loads ${mb(sums.code)} of code and engine (compressed) and ${mb(sums.media)} of pictures${later.length ? ", which publishing cuts to their previews" : ""}`);
  say(`${files.size} files, ${wrote} written to ${outDir}`);
  if (later.length) say(`${later.length} files are fetched when the site is published`);
  return { gaps, missing, later, files, media };
}
