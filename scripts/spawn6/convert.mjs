import { existsSync } from "node:fs";
import { join, posix } from "node:path";
import { walk } from "../spawn/ast.mjs";
import { BROWSER } from "../spawn/build.mjs";
import { openEngine } from "../spawn/engine.mjs";
import { Evaluator } from "../spawn/evaluate.mjs";
import { ROOT, laySite } from "../spawn/lay.mjs";
import { startOrder } from "../spawn/order.mjs";
import { NotData, literal } from "../spawn/literal.mjs";
import { AssetNames } from "../spawn/names.mjs";
import { SIX, indexPage, pageFiles, provided } from "../spawn/site.mjs";
import { cdnName } from "../../web/spawn6/read/shape.mjs";
import { cleanText, dataModule, gameModule, out, scriptModule } from "./modules.mjs";
import { pictureUses } from "./pictures.mjs";
import { Reach } from "./reach.mjs";
import { readGame, strings } from "./read.mjs";
import { Tree, isData, isScript } from "./tree.mjs";

const PAGE = "web/spawn6/page/index.html", KNOWN = new Set(["document", "audio", "sendAction"]);

export function builtins(root) {
  const names = provided(root, "web/spawn6/builtin");
  return { provider: (name) => (/^[\w-]+$/.test(name) ? names(`${name}.mjs`) : null), file: (name) => (existsSync(join(root, `web/spawn6/builtin/${name}.mjs`)) ? `spawn6/builtin/${name}.mjs` : null) };
}

function assetsOf(tree) {
  const out = new Map();
  for (const path of tree.files) {
    if (!path.startsWith("world.assets/")) continue;
    const name = posix.basename(path, ".yaml").replace(/~([0-9a-f]{2})/g, (_, hex) => String.fromCharCode(parseInt(hex, 16))).replace(/^\//, "");
    out.set(name, path);
  }
  return out;
}

function filled(names, tree, reach, game) {
  const maybe = new Set(), values = new Map(), add = (key, value) => { if (typeof value === "string" && value.length < 100) values.set(key, (values.get(key) ?? new Set()).add(value)); };
  names.open = names.open.filter(({ path, line, node }) => {
    if (node?.type !== "TemplateLiteral" || node.expressions.length !== 1) return true;
    const hole = node.expressions[0], key = hole.type === "Identifier" ? hole.name : hole.type === "MemberExpression" && !hole.computed ? hole.property.name : null;
    if (!key) return true;
    if (!values.size) {
      for (const { text, at } of game.texts) add(String(at.findLast((k) => typeof k === "string") ?? ""), text);
      for (const p of reach.paths) walk(tree.module(p).ast, (n) => { if (n.type === "Property" && !n.computed && n.value.type === "Literal") add(n.key.name ?? String(n.key.value), n.value.value); });
    }
    const [head, tail] = node.quasis.map((q) => q.value.cooked);
    let any = false;
    for (const value of values.get(key) ?? []) if (/^[\w.%/@+-]+$/.test(value) && !names.found.has(`${head}${value}${tail}`.replace(/^\//, "")) && names.add(`${head}${value}${tail}`, path, line)) { maybe.add(`${head}${value}${tail}`.replace(/^\//, "")); any = true; }
    return !any;
  });
  return maybe;
}

export function prepare(gameDir, { root = ROOT, builtin = builtins(root) } = {}) {
  const tree = new Tree(gameDir), game = readGame(tree), evaluator = new Evaluator(tree), reach = new Reach(tree, game, builtin.provider);
  reach.evaluate = (path, node) => evaluator.try(() => evaluator.expression(node, evaluator.module(path).frame)).value;
  reach.run();
  const gaps = [...game.problems.filter((p) => p.runs), ...reach.problems], files = new Map(), templates = {};
  for (const path of reach.scripts) {
    for (const [name, nodes] of tree.module(path).scopes.free) if (!BROWSER.has(name) && !KNOWN.has(name) && !(name in globalThis)) gaps.push({ path, line: nodes[0].loc.start.line, what: `the name ${name}: nobody provides it` });
    files.set(out(path), scriptModule(tree, path, builtin.file));
  }
  for (const path of reach.paths) if (isData(path)) {
    const { value } = tree.data(path), names = reach.imported.get(path) ?? new Set();
    for (const name of names) if (value === null || typeof value !== "object" || !Object.hasOwn(value, name)) gaps.push({ path, line: 1, what: `a script imports ${name}, which is not in it` });
    files.set(out(path), dataModule(value, names));
  }
  const start = startOrder(tree, reach.order);
  reach.order = start.order;
  for (const e of start.early) gaps.push({ path: e.path, line: e.line, what: `${e.name} of ${e.to} is used before that file has run: the two import each other` });
  const reads = [...reach.reads].sort(), texts = [...reach.files].sort();
  for (const path of texts) if (!files.has(`game/world/${path}`)) files.set(`game/world/${path}`, cleanText(tree, path));
  const wanted = new Map(reach.scripts.filter((p) => p.startsWith("templates/") || /\/templates\//.test(p)).map((p) => [p, new Set(tree.exportNames(p))]));
  for (const { path, name } of game.refs) if (name && reach.eager.has(path)) wanted.set(path, (wanted.get(path) ?? new Set()).add(name));
  for (const [path, names] of wanted) for (const name of names) {
    const line = game.refs.find((r) => r.path === path && r.name === name);
    if (!tree.hasExport(path, name)) { if (line) gaps.push({ path: line.from, line: line.line, what: `${path} has no ${name}` }); continue; }
    const got = evaluator.try(() => evaluator.exported(path, name));
    if (got.error || got.value === null || typeof got.value !== "object") continue;
    try { templates[`${path}#${name}`] = literal(got.value); } catch (error) { if (!(error instanceof NotData)) continue; }
  }
  return { tree, game, evaluator, reach, gaps, files, templates, reads, texts };
}

export async function convert(gameDir, outDir, said, say = () => {}) {
  const engine = said["without-engine"] ? new Map() : await openEngine({ given: said.engine, root: ROOT, cache: join(ROOT, "target/spawn-engine") });
  const { tree, game, evaluator, reach, gaps, files, templates, reads, texts } = prepare(gameDir), rows = Object.values(game.places).reduce((sum, p) => sum + p.rows.length, 0);
  say(`${Object.keys(game.places).length} places, ${rows} things in cells, ${reach.scripts.length} scripts reached, ${reach.eager.size} files of them at the start`);
  const names = new AssetNames(tree, evaluator), held = assetsOf(tree), { sidecars, useOf } = pictureUses(tree, reach.paths, game.texts);
  for (const path of reach.paths) names.module(path);
  for (const { text, path, line } of game.texts) names.text(cdnName(text) ?? text, path, line);
  for (const path of reads) if (/\.(ya?ml|json|scene)$/.test(path)) strings(tree.data(path).value, (text) => names.text(cdnName(text) ?? text, path, 1)); else if (!isScript(path)) names.text(tree.text(path), path, 1);
  const maybe = filled(names, tree, reach, game);
  say(`${names.found.size} assets`);
  const known = new Map();
  game.assets = {};
  for (const name of names.found.keys()) { const path = held.get(name); if (path) { game.assets[name] = tree.data(path).value; const { bytes } = game.assets[name] ?? {}; if (Number.isInteger(bytes)) known.set(name, bytes); } }
  const lacks = [], page = pageFiles(ROOT, lacks, { seeds: SIX, without: reach.sql ? [] : ["vendor/sqlite/"] });
  if (!existsSync(join(ROOT, PAGE))) lacks.push({ path: PAGE, line: 0, what: "is not there" });
  gaps.push(...lacks);
  const eager = [...reach.eager], laid = await laySite({
    root: ROOT, gameDir, outDir, said, say, game, world: tree, page, engine, made: files, names, local: reach.local, useOf, known, sidecars, maybe, gaps,
    isOwn: () => true, order: [...new Set([...eager, ...game.texts.map((t) => t.path)])], reached: reach.paths, out,
    worldText: () => gameModule({ game, reach, tree, templates, reads, texts }), index: (cover) => (existsSync(join(ROOT, PAGE)) ? indexPage(ROOT, { ...game, cover }, PAGE).replace("</head>", () => `${["game/world.mjs", ...eager.map(out)].map((href) => `<link rel="modulepreload" href="${href}">\n`).join("")}</head>`) : ""), hosts: [],
    notes: [...game.problems.filter((p) => !p.runs).map((p) => `\`${p.path}:${p.line}\` ${p.what}`), ...reach.notes, ...(reach.programs.size ? [`Programs a script reads as text, not modules: ${[...reach.programs].map((p) => `\`${p}\``).join(", ")}`] : [])],
    counts: { generation: 6, places: Object.keys(game.places).length, "things in cells": rows, "scripts reached": reach.scripts.length, "data files reached": reach.paths.length - reach.scripts.length, "text files a script may read": texts.length },
  });
  return { ...laid, game, world: tree, reach };
}
