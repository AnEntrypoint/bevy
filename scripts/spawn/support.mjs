import { readFileSync, writeFileSync } from "node:fs";
import { basename, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { walk } from "./ast.mjs";
import { sources, wordsOf } from "./capabilities.mjs";
import { generationOf } from "./generation.mjs";
import { ROOT } from "./lay.mjs";

const USAGE = "node scripts/spawn/support.mjs <game dir>...";
const NAMES = join(ROOT, "scripts/spawn/capabilities.json"), OWED = join(ROOT, "scripts/spawn/capabilities.owed.json"), DOC = join(ROOT, "docs/SPAWN_SUPPORT.md");
export const CLASSES = ["native", "library", "shim", "away", "missing"];

export function classify(name, { runtime, library, converter, stays }) {
  if (runtime.has(name)) return "native";
  if (library.has(name)) return "library";
  if (converter.has(name)) return "shim";
  return stays.has(name) ? "away" : "missing";
}

export function membersOf(ast, isRoot) {
  const found = [];
  walk(ast, (n) => {
    if (n.type !== "MemberExpression" || n.computed || !n.property.name) return;
    const object = n.object.type === "ChainExpression" ? n.object.expression : n.object;
    if (object.type === "Identifier" && isRoot(object)) found.push([object.name, n.property.name]);
    else if (object.type === "MemberExpression" && !object.computed && object.object.type === "Identifier" && isRoot(object.object)) found.push([object.object.name, object.property.name, n.property.name]);
  });
  return found;
}

const imported = (s) => s.type === "ImportDefaultSpecifier" ? "default" : s.type === "ImportNamespaceSpecifier" ? "*" : s.imported?.name ?? s.imported?.value ?? "*";
const importsOf = (ast) => ast.body.filter((n) => n.type === "ImportDeclaration").flatMap((n) => (n.specifiers.length ? n.specifiers : [null]).map((s) => [n.source.value, s ? imported(s) : "*"]));

async function usesOf6(dir, have) {
  const { prepare, builtins } = await import("../spawn6/convert.mjs");
  const { tree, reach } = prepare(dir), builtin = builtins(ROOT), uses = [];
  for (const path of reach.scripts) {
    const { ast, scopes } = tree.module(path);
    for (const [source, name] of importsOf(ast)) {
      if (!source.startsWith("builtin/")) continue;
      const names = builtin.provider(source.slice(8));
      uses.push({ api: `${source} ${name}`, is: names && (name === "*" || name === "default" || names.has(name)) ? "native" : "missing" });
    }
    for (const chain of membersOf(ast, (n) => n.name === "ctx")) {
      for (let end = 2; end <= chain.length; end++) {
        const name = chain[end - 1];
        if (have.reference.has(name)) uses.push({ api: chain.slice(0, end).join("."), is: classify(name, have) });
      }
    }
    for (const name of scopes.free.keys()) if (have.reference.has(name)) uses.push({ api: name, is: classify(name, have) });
  }
  return uses;
}

async function usesOf7(dir, have) {
  const { prepare } = await import("./convert.mjs");
  const { world, reach } = await prepare(dir, { offline: true }), uses = [];
  const contract = await import("../../web/spawn/core/contract.mjs"), given = new Set(Object.keys(contract.names ?? contract.default?.names ?? {}));
  for (const path of reach.paths) {
    if (world.origin(path) !== "game" || !/\.m?js$/.test(path)) continue;
    const { ast, scopes } = world.module(path);
    for (const [source, name] of importsOf(ast)) {
      const to = world.resolve(source, path), origin = to && world.origin(to);
      if (origin === "game") continue;
      uses.push({ api: `${to ?? source} ${name}`, is: origin === "ours" ? providedBy(world.module(to).ast, name) : origin === "library" ? "library" : "missing" });
    }
    const free = new Set(scopes.free.keys());
    for (const name of free) if (given.has(name) || have.reference.has(name)) uses.push({ api: name, is: classify(name, have) });
    for (const chain of membersOf(ast, (n) => free.has(n.name) && (given.has(n.name) || have.reference.has(n.name)))) if (have.reference.has(chain[1])) uses.push({ api: chain.slice(0, 2).join("."), is: classify(chain[1], have) });
  }
  return uses;
}

export function providedBy(ast, name) {
  const own = new Set(), keeps = ast.body.some((n) => n.type === "ExportAllDeclaration");
  for (const n of ast.body) if (n.type === "ExportNamedDeclaration") for (const d of n.declaration?.declarations ?? (n.declaration ? [n.declaration] : n.specifiers)) own.add(d.id?.name ?? d.exported?.name);
  return !keeps || own.has(name) ? "native" : "library";
}

const texts = (dirs) => dirs.flatMap((d) => sources(d));
function haveOf(generation, areas, owed, library) {
  const six = generation === 6;
  return {
    reference: new Set(areas.filter((a) => a.generation === generation).flatMap((a) => a.names)),
    runtime: wordsOf(texts(six ? ["web/spawn6", "web/spawn/device", "web/spawn/lib", "web/shell"] : ["web/spawn", "web/shell", "wasm-spawn"])),
    converter: wordsOf(texts(six ? ["scripts/spawn6"] : ["scripts/spawn"])),
    library,
    stays: new Set(owed.filter((o) => o.generation === generation).flatMap((o) => o.stays ?? [])),
  };
}

export function document(games) {
  const rows = new Map();
  for (const { name, generation, uses } of games) for (const { api, is } of uses) {
    const key = `${generation} ${api}`, row = rows.get(key) ?? { generation, api, is, games: new Set() };
    row.games.add(name); rows.set(key, row);
  }
  const all = [...rows.values()].sort((a, b) => b.generation - a.generation || CLASSES.indexOf(b.is) - CLASSES.indexOf(a.is) || a.api.localeCompare(b.api));
  const count = (list, is) => list.filter((r) => r.is === is).length;
  const lines = ["# Where each API the corpus games use is provided", "", "Written by `node scripts/spawn/support.mjs <game dir>...`; do not edit it by hand. An API is an import from outside the game's own files, or a name of Spawn's reference that a reached game script reads as a global or as a member of one (of `ctx` on Spawn 6). native: bevy's runtime provides it. library: only Spawn's library, copied from the game's download, provides it. shim: only code of the converter names it. away: it needs Spawn's own servers. missing: nothing provides it. Members are matched by name, so native says the runtime names it, not that its behaviour was compared with Spawn.", "", `Games: ${games.map((g) => `${g.name} (Spawn ${g.generation})`).join(", ")}.`, "", `| Spawn | ${CLASSES.join(" | ")} | all |`, `|---|${CLASSES.map(() => "---|").join("")}---|`];
  for (const g of [7, 6]) { const of = all.filter((r) => r.generation === g); lines.push(`| ${g} | ${CLASSES.map((c) => count(of, c)).join(" | ")} | ${of.length} |`); }
  lines.push("", "| Spawn | API | Class | Games |", "|---|---|---|---|", ...all.map((r) => `| ${r.generation} | ${r.api.replaceAll("|", "\\|")} | ${r.is} | ${[...r.games].sort().join(", ")} |`), "");
  return { text: lines.join("\n"), rows: all };
}

async function main(argv) {
  if (!argv.length) throw new Error(USAGE);
  const areas = JSON.parse(readFileSync(NAMES, "utf8")), owed = JSON.parse(readFileSync(OWED, "utf8")), games = [], shared = {};
  for (const dir of argv.map((d) => resolve(d))) {
    const generation = generationOf(dir), name = basename(dir);
    let library = new Map();
    if (generation === 7) {
      const { prepare } = await import("./convert.mjs"), { world, reach } = await prepare(dir, { offline: true });
      library = wordsOf(reach.paths.filter((p) => world.origin(p) === "library" && /\.m?js$/.test(p)).map((p) => [p, String(world.bytes(p))]));
    }
    shared[generation] ??= haveOf(generation, areas, owed, new Map());
    games.push({ name, generation, uses: await (generation === 6 ? usesOf6 : usesOf7)(dir, { ...shared[generation], library }) });
    console.error(name);
  }
  const { text, rows } = document(games);
  writeFileSync(DOC, text);
  console.log(`${relative(ROOT, DOC)}: ${rows.length} APIs, ${CLASSES.map((c) => `${rows.filter((r) => r.is === c).length} ${c}`).join(", ")}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) try { await main(process.argv.slice(2)); } catch (error) { console.error(error.stack ?? error.message); process.exit(1); }
