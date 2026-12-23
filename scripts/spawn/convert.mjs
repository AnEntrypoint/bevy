import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as contract from "../../web/spawn/core/contract.mjs";
import { extensionOf, fetchAssets, worldFiles } from "./assets.mjs";
import { build } from "./build.mjs";
import { openEngine } from "./engine.mjs";
import { Library, openCached, openLibrary } from "./library.mjs";
import { literal } from "./literal.mjs";
import { AssetNames } from "./names.mjs";
import { weigh } from "./publish-media.mjs";
import { rateOf, setLimits, sha } from "./net.mjs";
import { pictureUses } from "./pictures.mjs";
import { FRAME, INPUT } from "./reach.mjs";
import { readGame } from "./read.mjs";
import { hostUses, reportText, unheard } from "./report.mjs";
import { readReplaced } from "./replaced.mjs";
import { buildOf, ignoreList, indexPage, pageFiles, provided, publisher, readme, workflow, worldModule, writeSite } from "./site.mjs";
import { World } from "./world.mjs";

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const USAGE = "node scripts/spawn/convert.mjs <game dir> <out dir> [--library <dir>] [--world <id>] [--token-file <file>] [--engine <dir>] [--id <word>] [--refresh] [--without-engine] [--offline] [--media <all|remote>] [--at-once <count>] [--rate <bytes a second, such as 60k>]";
const VALUES = new Set(["library", "world", "token-file", "engine", "id", "media", "at-once", "rate"]), FLAGS = new Set(["refresh", "without-engine", "offline"]);

export function readArguments(list) {
  const said = { _: [] };
  for (let i = 0; i < list.length; i++) {
    const a = list[i];
    if (!a.startsWith("--")) { said._.push(a); continue; }
    const [name, value] = a.slice(2).split(/=(.*)/s);
    if (FLAGS.has(name)) said[name] = true;
    else if (VALUES.has(name)) { said[name] = value ?? list[++i]; if (said[name] === undefined) throw new Error(`--${name} needs a value`); }
    else throw new Error(`--${name}: no such option\n${USAGE}`);
  }
  if (said._.length !== 2) throw new Error(USAGE);
  if (said.media !== undefined && !["all", "remote"].includes(said.media)) throw new Error(`--media ${said.media}: say all or remote`);
  if (said["at-once"] !== undefined && !/^[1-9]\d?$/.test(said["at-once"])) throw new Error(`--at-once ${said["at-once"]}: say a count from 1 to 99`);
  if (said.rate !== undefined) rateOf(said.rate);
  return said;
}

async function libraryOf(game, said, cache) {
  if (said.library) return Library.local(resolve(said.library));
  const tokenFile = resolve(said["token-file"] ?? process.env.SPAWN_TOKEN_FILE ?? join(homedir(), ".spawn", "token"));
  if (said.offline) return openCached(join(cache, "spawn-library"));
  return openLibrary({ game, cache: join(cache, "spawn-library"), world: said.world, tokenFile, refresh: said.refresh });
}

const mb = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;
function firstFiles({ files, media, cover, eager, out, names, lazy }) {
  const early = new Set(eager), late = new Set(lazy.filter((path) => !early.has(path)).map(out)), shown = new Set(cover ? [cover] : []);
  const code = [...files.keys()].filter((path) => path === "index.html" || (/^(game|spawn|shell|vendor)\//.test(path) && !path.startsWith("game/worker/") && !late.has(path)));
  for (const [name, at] of names) if (early.has(at.path) && media[name] && /\.(png|jpe?g|webp|pbr\.json)$/.test(name)) { shown.add(media[name]); if (name.endsWith(".pbr.json")) for (const map of Object.values(JSON.parse(files.get(media[name]).toString()).maps ?? {})) shown.add(map); }
  return { code: code.sort(), media: [...shown].sort() };
}

const git = (game, ...words) => { try { return execFileSync("git", ["-C", game, ...words], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim(); } catch { return ""; } };
const originOf = (game) => { const url = git(game, "remote", "get-url", "origin").replace(/^https?:\/\/[^@/]*@/, "https://"); return url && `${url}\n${git(game, "rev-parse", "--show-prefix")}`; };

export function gapsOf({ made, game, reach, world, root }) {
  const gaps = [...game.problems.filter((p) => p.runs), ...made.report], names = provided(root), seen = new Set();
  for (const u of made.unknown) if (!seen.has(u.name + u.path)) { seen.add(u.name + u.path); gaps.push({ path: u.path, line: u.line, what: `the name ${u.name}: nobody provides it` }); }
  for (const e of unheard(world, reach.paths, contract.events)) gaps.push({ path: e.path, line: e.line, what: `on("${e.name}"): nobody tells of it` });
  const used = new Map(), lacks = [];
  for (const [path, text] of made.files) {
    if (!/\.m?js$/.test(path)) continue;
    const head = String(text).slice(0, String(text).indexOf("\n") >>> 0);
    for (const m of head.matchAll(/import\{([^}]*)\}from"([^"]+)"/g)) { const from = posix.normalize(posix.join(posix.dirname(path), m[2])); if (from.startsWith("spawn/")) for (const s of m[1].split(",")) { const k = `${from.slice(6)}\n${s.split(" as ")[0].trim()}`; if (!used.has(k)) used.set(k, path); } }
  }
  for (const [k, path] of used) { const [file, name] = k.split("\n"), all = names(file); if (!all?.has(name)) lacks.push({ path: `web/spawn/${file}`, line: 0, what: all ? `does not export ${name}, which ${path} and maybe others import` : `is not there; ${path} imports ${name} from it` }); }
  return [...gaps, ...lacks];
}

export async function prepare(gameDir, said, say = () => {}) {
  const cache = join(ROOT, "target"), library = await libraryOf(gameDir, said, cache);
  const world = new World(gameDir, library, readReplaced(ROOT));
  const game = readGame(world);
  say(`${game.tools.length} tools, ${game.blocks.length} things in files, library ${library.build}`);
  const out = (path) => `game/world/${path}`, threadOut = (path) => `game/worker/${path}`;
  const made = await build({ world, game, names: contract.names, rewriteFrom: contract.rewriteFrom, out, threadOut }), { reach } = made;
  const ahead = [FRAME, INPUT].filter((p) => reach.eager.has(p) && world.module(p).exports.names.has("step") && !game.tools.some((t) => t.path === p));
  if (reach.eager.has(FRAME) && !ahead.includes(FRAME) && !game.tools.some((t) => t.path === FRAME)) ahead.unshift(FRAME);
  game.tools.unshift(...ahead.map((path) => ({ path, later: false, unlisted: true })));
  say(`${reach.paths.length} files reached, ${reach.eager.size} of them at the start, ${reach.threads.size + reach.worklets.size} threads`);
  return { cache, library, world, game, made, reach, out, gaps: gapsOf({ made, game, reach, world, root: ROOT }) };
}

export async function convert(gameDir, outDir, said, say = () => {}) {
  if (!existsSync(gameDir) || !statSync(gameDir).isDirectory()) throw new Error(`${gameDir}: no such folder`);
  setLimits({ atOnce: Number(said["at-once"] ?? 1), rate: said.rate === undefined ? 0 : rateOf(said.rate) });
  const engine = said["without-engine"] ? new Map() : await openEngine({ given: said.engine && resolve(said.engine), root: ROOT, cache: join(ROOT, "target/spawn-engine") });
  const { cache, library, world, game, made, reach, out, gaps } = await prepare(gameDir, said, say);
  const names = new AssetNames(world, made.evaluator), scanned = [...new Set([...reach.paths, ...made.threadFiles, ...[...reach.worklets.values()].flatMap((s) => [...s])])].filter((p) => world.origin(p) !== "ours");
  for (const path of scanned) names.module(path);
  for (const b of game.blocks) names.value(b.props, b.file, b.line, new Set(), 0);
  if (game.cover.startsWith("cdn/")) names.add(game.cover, "world.config.yaml", 0);
  say(`${names.found.size} assets`);
  const remote = said.media === "remote", assets = await fetchAssets(names.found, { cache: join(cache, "spawn-assets"), offline: Boolean(said.offline), remote, useOf: pictureUses(world, scanned, game.blocks), say });
  const files = new Map([...pageFiles(ROOT, gaps), ...engine, ...made.files, ...assets.files]), media = { ...assets.media };
  for (const set of assets.sets) for (const map of Object.values(JSON.parse(files.get(set).toString()).maps ?? {})) if (/^media\//.test(map)) media[map] = map;
  for (const [path, at] of worldFiles(world, scanned, game.blocks)) { const bytes = world.bytes(path), to = `media/${sha(bytes).slice(0, 24)}${extensionOf(path)}`; files.set(to, bytes); media[path] = to; if (at === null) break; }
  let cover = "";
  if (game.cover) { if (!media[game.cover] && world.files.has(game.cover)) { const bytes = world.bytes(game.cover), to = `media/${sha(bytes).slice(0, 24)}${extensionOf(game.cover)}`; files.set(to, bytes); media[game.cover] = to; } cover = media[game.cover] ?? (/^https:\/\//.test(game.cover) ? game.cover : ""); }
  for (const f of assets.failed) gaps.push({ ...names.found.get(f.name.replace(/\.rig$/, "")), what: `${f.name}: ${f.why}` });
  const missing = assets.missing.map((name) => ({ ...names.found.get(name), what: name }));
  for (const m of missing) if (world.origin(m.path) === "game" || m.path === "world.config.yaml") gaps.push({ ...m, what: `${m.what}: the asset store has none` });

  const absent = Object.fromEntries([...reach.absent()].map(([name, a]) => [name, { path: a.path, line: a.line, known: a.known }]));
  const order = [...new Set([...game.tools.filter((t) => !t.later).map((t) => t.path), ...reach.eager])];
  const id = said.id ?? sha(originOf(gameDir) || game.name).slice(0, 12);
  files.set("game/media.mjs", `export default ${JSON.stringify(media, null, 1)};
`);
  files.set("game/previews.mjs", `export default ${JSON.stringify(assets.previews, null, 1)};
`);
  files.set("game/world.mjs", worldModule({ game, properties: made.properties, types: made.types, reach, absent, out, order }));
  files.set("game/all.mjs", order.map((path) => `import "./world/${path}";\n`).join(""));
  files.set("index.html", indexPage(ROOT, { ...game, cover }));
  const buildId = buildOf(files);
  files.set("game/site.mjs", `import media from "./media.mjs";
import previews from "./previews.mjs";
export default { id: ${JSON.stringify(id)}, build: ${JSON.stringify(buildId)}, name: ${JSON.stringify(game.name)}, description: ${JSON.stringify(game.description)}, settings: ${literal(game.settings)}, media, previews };
`);
  files.set(".nojekyll", "");
  files.set(".github/workflows/pages.yml", workflow(assets.later.length > 0));
  const later = assets.later.map((f) => ({ ...f, ...names.found.get(f.names[0].replace(/(\.rig| \S+)$/, "")) }));
  const first = firstFiles({ files, media, cover, eager: order, out, names: names.found, lazy: reach.paths });
  if (later.length) for (const [path, text] of publisher(ROOT, { ...assets, first })) files.set(path, text);
  const ignored = ignoreList(assets.later);
  if (ignored) files.set(".gitignore", ignored);
  files.set("README.md", readme(game));
  const hosts = hostUses(world, reach.paths, made.evaluator), aside = game.problems.filter((p) => !p.runs);
  const notes = [
    ...aside.map((p) => `\`${p.path}:${p.line}\` ${p.what}`),
    ...(Object.keys(absent).length ? [`Properties that code asks for and nothing gives, so their files were left out: ${Object.keys(absent).map((n) => `\`${n}\``).join(", ")}`] : []),
    ...(said["without-engine"] ? ["Written without the engine: the page does not start."] : []),
  ];
  files.set("CONVERSION.md", reportText({ game, gaps, hosts, missing, later, open: names.open.map((o) => ({ path: o.path, line: o.line, what: `\`${o.text.slice(0, 160).replace(/`/g, "'")}\`` })), notes, counts: { "library build": library.build, "game files reached": reach.paths.filter((p) => world.origin(p) === "game").length, "library files reached": reach.paths.filter((p) => world.origin(p) === "library").length, "files replaced for the engine": reach.paths.filter((p) => world.origin(p) === "ours").length, "files in the site": files.size + 1, assets: Object.keys(media).length, build: buildId } }));
  const wrote = writeSite(outDir, files), sizes = new Map(later.filter((f) => f.bytes !== null).map((f) => [f.at, f.bytes])), load = weigh(outDir, first, sizes);
  say(`before the first frame a player loads ${mb(load.code)} of code and engine (compressed) and ${mb(load.media)} of pictures${later.length ? ", which publishing cuts to their previews" : ""}`);
  say(`${files.size} files, ${wrote} written to ${outDir}`);
  if (later.length) say(`${later.length} files are fetched when the site is published`);
  return { gaps, missing, later, files, media, made, game, world };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const said = readArguments(process.argv.slice(2)), { gaps } = await convert(resolve(said._[0]), resolve(said._[1]), said, (line) => console.error(line));
    for (const g of gaps) console.error(`${g.path}:${g.line}: ${g.what}`);
    if (gaps.length) { console.error(`${gaps.length} not carried over: ${join(resolve(said._[1]), "CONVERSION.md")}`); process.exitCode = 2; }
  } catch (error) { console.error(error.message); if (process.env.DEBUG) console.error(error.stack); process.exitCode = 1; }
}
