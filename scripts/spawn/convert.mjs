import { existsSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { join, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as contract from "../../web/spawn/core/contract.mjs";
import { sources as writtenSources } from "../../web/spawn/device/cpu.mjs";
import { worldFiles } from "./assets.mjs";
import { isFunction, parse, walk } from "./ast.mjs";
import { build } from "./build.mjs";
import { openEngine } from "./engine.mjs";
import { Library, cachedBuilds, openBuild, openCached, openLibrary } from "./library.mjs";
import { ROOT, laySite } from "./lay.mjs";
import { AssetNames } from "./names.mjs";
import { generationOf } from "./generation.mjs";
import { rateOf, setLimits } from "./net.mjs";
import { startOrder } from "./order.mjs";
import { pictureUses } from "./pictures.mjs";
import { FRAME, INPUT } from "./reach.mjs";
import { readGame } from "./read.mjs";
import { CLOSED, hostUses, lacking, membersOf, unheard, wantsSql } from "./report.mjs";
import { NEVER_LINKED, unsaidWords } from "./shader-words.mjs";
import { readReplaced } from "./replaced.mjs";
import { indexPage, pageFiles, provided, worldModule } from "./site.mjs";
import { World } from "./world.mjs";

export { ROOT };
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

export function unwritten(world, files) {
  const found = [];
  for (const [made, text] of files) {
    const path = made.match(/^game\/(?:world|worker)\/(.+\.m?js)$/)?.[1];
    if (!path || !/from"[^"]*spawn\/device\/cpu\.mjs"/.test(String(text).slice(0, String(text).indexOf("\n") >>> 0))) continue;
    walk(world.module(path).ast, (n) => {
      if (n.type !== "CallExpression" || n.callee.name !== "cpu") return;
      const said = n.arguments[0]?.type === "Literal" ? String(n.arguments[0].value) : null;
      if (said !== null && world.origin(path) === "library" && writtenSources.includes(posix.join(posix.dirname(path), said))) return;
      found.push({ path, line: n.loc.start.line, what: `cpu(${said === null ? "a name made as the game runs" : JSON.stringify(said)}): no door hands out C sources and bevy has no replacement for this one` });
    });
  }
  return found;
}

export function unexported(world, paths) {
  const found = [];
  for (const path of paths) for (const s of world.module(path).ast.body) {
    if (!s.source || (s.type !== "ImportDeclaration" && s.type !== "ExportNamedDeclaration") || s.source.value.startsWith("spawn/")) continue;
    const to = world.resolve(s.source.value, path);
    if (!to || !/\.m?js$/.test(to)) continue;
    for (const q of s.specifiers) {
      if (q.type === "ImportNamespaceSpecifier") continue;
      const said = s.type === "ExportNamedDeclaration" ? q.local : q.type === "ImportSpecifier" ? q.imported : null, name = said ? said.name ?? said.value : "default";
      if (!world.hasExport(to, name)) found.push({ path, line: q.loc.start.line, what: `imports ${name} from ${to}, which does not export it, so the game cannot start` });
    }
  }
  return found;
}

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
  const closed = new Map(Object.entries(CLOSED).map(([name, file]) => [name, membersOf(parse(readFileSync(join(root, "web/spawn", file), "utf8"), file), name)]));
  const scripts = [...new Set([...reach.paths, ...made.threadFiles, ...[...reach.worklets.values()].flatMap((set) => [...set])])].filter((p) => /\.m?js$/.test(p) && world.has(p));
  return [...gaps, ...lacks, ...unexported(world, scripts), ...unwritten(world, made.files), ...lacking(world, reach.paths, closed), ...unsaid(made.files)];
}

export function unsaid(files) {
  const modules = [];
  for (const [path, text] of files) if (/^game\/(world|worker)\/.+\.m?js$/.test(path)) modules.push({ path: path.replace(/^game\/(world|worker)\//, ""), ast: parse(String(text), path) });
  return unsaidWords(modules).filter((one) => !NEVER_LINKED.includes(one.name)).map((one) => ({ path: one.path, line: one.line, what: `the shader word ${one.name}: nobody says it` }));
}

export function unread(world, paths) {
  const imported = new Set(), whole = new Set(), found = [];
  for (const path of paths) walk(world.module(path).ast, (n) => {
    if (!n.source || n.type === "ImportExpression" && n.source.type !== "Literal") return;
    const to = world.resolve(n.source.value, path);
    if (!to) return;
    if (n.type === "ImportDeclaration") for (const s of n.specifiers) s.type === "ImportNamespaceSpecifier" ? whole.add(to) : imported.add(`${to}\n${s.imported?.name ?? "default"}`);
    else if (n.type === "ExportNamedDeclaration") for (const s of n.specifiers) imported.add(`${to}\n${s.local.name}`);
    else whole.add(to);
  });
  for (const path of paths) {
    if (world.origin(path) !== "game" || whole.has(path) || !world.module(path).exports.names.has("schema")) continue;
    for (const s of world.module(path).ast.body) if (s.type === "ExportNamedDeclaration" && s.declaration?.type === "VariableDeclaration") for (const d of s.declaration.declarations) if (d.id.type === "Identifier" && d.init && !isFunction(d.init) && !Object.hasOwn(contract.exportsRead, d.id.name) && !imported.has(`${path}\n${d.id.name}`)) found.push({ path, line: d.loc.start.line, what: `${d.id.name}: a property file exports it, and neither the engine nor another file reads it` });
  }
  return found;
}

export async function prepare(gameDir, said, say = () => {}, given = null) {
  const cache = join(ROOT, "target"), library = given ?? await libraryOf(gameDir, said, cache);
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

async function prepareSteady(gameDir, said, say) {
  for (let again = 2; ; again--) {
    try { return await prepare(gameDir, said, say); } catch (error) { if (!error.moved || !again) throw error; say(`${error.message}; starting again`); }
  }
}

export async function withoutGaps(gameDir, said, say = () => {}, builds = join(ROOT, "target/spawn-library")) {
  let current = await prepareSteady(gameDir, said, say);
  if (!current.gaps.length || said.library) return current;
  const { build: newest } = current.library;
  const short = `Spawn's library build ${newest} leaves ${current.gaps.length} thing${current.gaps.length === 1 ? "" : "s"} not carried over (${current.gaps.slice(0, 3).map((g) => `${g.path}:${g.line} ${g.what}`).join("; ")})`;
  current = null;
  for (const build of cachedBuilds(builds)) {
    if (build === newest) continue;
    let older;
    try { older = await prepare(gameDir, said, () => {}, openBuild(builds, build)); } catch (error) { say(`cached library build ${build} cannot be used: ${error.message}`); continue; }
    if (older.gaps.length) continue;
    const fallback = `${short}. Converted with cached build ${build} instead, the newest one here that leaves nothing out`;
    say(fallback);
    return { ...older, fallback };
  }
  say(`${short}, and no cached library build converts without gaps`);
  return prepare(gameDir, said, () => {}, openBuild(builds, newest));
}

const warningsOf = ({ fallback, library }) => [library.stale, fallback].filter(Boolean);

export async function convert(gameDir, outDir, said, say = () => {}) {
  if (!existsSync(gameDir) || !statSync(gameDir).isDirectory()) throw new Error(`${gameDir}: no such folder`);
  if (generationOf(gameDir) === 6) return (await import("../spawn6/convert.mjs")).convert(gameDir, outDir, said, say);
  setLimits({ atOnce: Number(said["at-once"] ?? 1), rate: said.rate === undefined ? 0 : rateOf(said.rate) });
  const engine = said["without-engine"] ? new Map() : await openEngine({ given: said.engine && resolve(said.engine), root: ROOT, cache: join(ROOT, "target/spawn-engine") });
  const { cache, library, world, game, made, reach, out, gaps, fallback } = await withoutGaps(gameDir, said, say);
  const names = new AssetNames(world, made.evaluator), scanned = [...new Set([...reach.paths, ...made.threadFiles, ...[...reach.worklets.values()].flatMap((s) => [...s])])].filter((p) => world.origin(p) !== "ours");
  for (const path of scanned) names.module(path);
  for (const b of game.blocks) names.value(b.props, b.file, b.line, new Set(), 0);
  if (game.cover.startsWith("cdn/")) names.add(game.cover, "world.config.yaml", 0);
  say(`${names.found.size} assets`);
  const absent = Object.fromEntries([...reach.absent()].map(([name, a]) => [name, { path: a.path, line: a.line, known: a.known }]));
  const order = [...new Set([...game.tools.filter((t) => !t.later).map((t) => t.path), ...reach.eager])];
  const start = startOrder(world, order);
  for (const e of start.early) gaps.push({ path: e.path, line: e.line, what: `${e.name} of ${e.to} is used before that file has run: the two import each other` });
  made.files.set("game/all.mjs", start.order.map((path) => `import "./world/${path}";\n`).join(""));
  const count = (origin) => reach.paths.filter((p) => world.origin(p) === origin).length;
  const laid = await laySite({
    root: ROOT, gameDir, outDir, said, say, game, world, page: pageFiles(ROOT, gaps, { without: wantsSql(world, reach.paths, made.evaluator) ? [] : ["vendor/sqlite/"] }), engine, made: made.files, names, local: worldFiles(world, scanned, game.blocks).keys(), useOf: pictureUses(world, scanned, game.blocks), gaps,
    isOwn: (path) => world.origin(path) === "game" || path === "world.config.yaml", order, reached: reach.paths, out, threads: [...reach.threads.keys(), ...reach.worklets.keys()].map(out),
    worldText: () => worldModule({ game, properties: made.properties, types: made.types, reach, absent, out, order }), index: (cover) => indexPage(ROOT, { ...game, cover }), hosts: hostUses(world, reach.paths, made.evaluator),
    notes: [...warningsOf({ fallback, library }).map((w) => `**${w}**`), ...unread(world, reach.paths).map((p) => `\`${p.path}:${p.line}\` ${p.what}`), ...game.problems.filter((p) => !p.runs).map((p) => `\`${p.path}:${p.line}\` ${p.what}`), ...(Object.keys(absent).length ? [`Properties that code asks for and nothing gives, so their files were left out: ${Object.keys(absent).map((n) => `\`${n}\``).join(", ")}`] : [])],
    counts: { "library build": library.build, "game files reached": count("game"), "library files reached": count("library"), "files replaced for the engine": count("ours") },
  });
  const mentioned = laid.missing.filter((m) => m.mention);
  return { ...laid, made, game, world, warnings: [...warningsOf({ fallback, library }), ...mentioned.map((m) => `${m.path}:${m.line}: ${m.what} is named in a long text and the asset store has none`)] };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const said = readArguments(process.argv.slice(2)), { gaps, warnings = [] } = await convert(resolve(said._[0]), resolve(said._[1]), said, (line) => console.error(line));
    for (const w of warnings) console.error(`WARNING: ${w}`);
    for (const g of gaps) console.error(`${g.path}:${g.line}: ${g.what}`);
    if (gaps.length) { console.error(`CONVERSION FAILED: ${gaps.length} thing${gaps.length === 1 ? "" : "s"} the game uses could not be carried over, so ${resolve(said._[1])} is incomplete. Listed above and in ${join(resolve(said._[1]), "CONVERSION.md")}`); process.exitCode = 2; }
  } catch (error) { console.error(error.message); if (process.env.DEBUG) console.error(error.stack); process.exitCode = 1; }
}
