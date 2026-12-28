import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parse, walk } from "./ast.mjs";
import { generationOf } from "./generation.mjs";
import { ROOT } from "./lay.mjs";
import { openCached } from "./library.mjs";

const USAGE = "node scripts/spawn/capabilities.mjs [--read <game dir>...] [--missing [part]] | --learn <folder of Spawn 7's reference> <folder of Spawn 6's reference>";
const NAMES = join(ROOT, "scripts/spawn/capabilities.json"), SAID = join(ROOT, "scripts/spawn/capabilities.said.json"), USED = join(ROOT, "scripts/spawn/capabilities.used.json"), OWED = join(ROOT, "scripts/spawn/capabilities.owed.json"), DOC = join(ROOT, "docs/SPAWN_CAPABILITIES.md");
const PLAIN = new Set("string number boolean unknown void null undefined true false readonly keyof extends export import from const new type interface function return Promise Record Partial Extract Exclude ReadonlyArray Array Map Set Math ctx opts options args params payload str num bool deg int the and with for not each one into its that this when where what only also they their them from".split(" "));
const FROM_BROWSER = new Set(["canShare", "download", "ttf", "ImageCapture", "grabFrame"]), STAND_IN = new Set(["property_field", "property_field_x", "name_count", "name_k", "lib/name"]);
const NO_NAMES = { "Spawn game API": ["startedAt", "elapsedSeconds"], "Spec Patches & Scripts": ["lobby"], "Behavior Hooks": ["Declaring", "seedAll"], ObjectProperties: ["ObjectPropertiesSpec"], ObjectSpec: ["ObjectPropertiesSpec"], "TerrainDef heightmap (full)": ["LiquidSpec"], InputActionDef: ["Gamepads"], InputsDef: ["reservedAxisAliasesReported"], spline: ["SplineSampleOptions"], scatter: ["avoidStructures", "ScatterInstanceOverride"], FieldLayerHandle: ["chunkKey"], PlaceFieldsHandle: ["fieldName"], PlaceObjectsCollection: ["objectId"], PlacesCollection: ["placeName"], "builtin/tsl": ["math", "workgroup", "atomics", "typedArray", "uvw", "coord"], "builtin/three": ["cdn"], "builtin/vibe": ["banks", "energy"] };
const PART6 = [[/builtin\/physics|joints|ragdoll/i, "Physics"], [/builtin\/(tsl|three|lighting|water|postfx)|AtmosphereDef|PrimitiveSpec|Looks|Material|Look|Sky|Light|Fog/i, "Draw6"], [/audio|UI rules|inputs|player settings|mobile|Selection|Settings|Haptic|Hud|Buyable|headset|Music|Sound/i, "Page6"], [/trade|places|portal|room|presence|Party|Guild/i, "Rooms"], [/./, "World6"]];
const PART7 = [[/^(server|a spawn game|places|properties|tools|change over time|who runs a line|files)$/, "Memory"], [/^(physics|vehicles)$/, "Physics"], [/^(drawing|modeling|light|land|effects)$/, "Drawing"], [/^(globals|input|boxes|sound|assets|page|screens)$/, "Device"], [/^players$/, "Rooms"], [/./, "Memory"]];
const partOf = (generation, area) => (generation === 6 ? PART6 : PART7).find(([is]) => is.test(area))[1];

const list = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => e.name.startsWith(".") || e.name === "node_modules" ? [] : e.isDirectory() ? list(join(dir, e.name)) : [join(dir, e.name)]);

export function namesIn(text) {
  const names = new Set(), open = [], bare = text.replace(/\/\/[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'/g, " ");
  for (const m of bare.matchAll(/[({[]|[)}\]]|(\.\s*)?([A-Za-z_$][\w$]*)(?=(\s*(?:<[^<>()]*>)?\s*\()?(\s*\??\s*:)?)/g)) {
    if (/^[({[]$/.test(m[0])) open.push(m[0]);
    else if (/^[)}\]]$/.test(m[0])) open.pop();
    else if (!PLAIN.has(m[2]) && m[2].length > 1 && (m[1] || m[3] || m[4] && open.at(-1) !== "(")) names.add(m[2]);
  }
  return names;
}

function areas6(folder) {
  const found = [];
  for (const file of readdirSync(folder).filter((f) => /^\d\d-.*\.md$/.test(f)).sort()) {
    const text = readFileSync(join(folder, file), "utf8").replaceAll("Jayzee", "Spawn").replaceAll("jayzee", "spawn"), title = text.match(/^#+ (.*)$/m)?.[1] ?? file, code = [...text.matchAll(/^```.*\n([\s\S]*?)^```/gm)].map((m) => m[1]).join("\n");
    const types = [...code.matchAll(/^([A-Z]\w*)(?:<[^>]*>)? = [\s\S]*?(?=^[A-Z]\w*(?:<[^>]*>)? = |(?![\s\S]))/gm)];
    if (/^(39|4[0-4]|47)-/.test(file) && types.length) for (const [body, name] of types) found.push({ generation: 6, area: name, names: [...namesIn(body.slice(name.length))] });
    else {
      const names = namesIn(code);
      if (/builtin-(tsl|three|lighting|postfx|water)/.test(file)) for (const m of code.replace(/\/\/[^\n]*/g, "").matchAll(/(?<=^|[,|:;(]\s*)([a-zA-Z_]\w{2,})(?=\s*(?:[,;|)\n]|$))/g)) if (!PLAIN.has(m[1])) names.add(m[1]);
      found.push({ generation: 6, area: title, names: [...names] });
    }
  }
  return withShapes(found, readFileSync(join(folder, "game16/docs-shapes.md"), "utf8"));
}

export function withShapes(areas, text) {
  const all = new Set(areas.filter((a) => a.generation === 6).flatMap((a) => a.names)), out = areas.map((a) => ({ ...a, names: [...a.names] }));
  for (const part of text.split(/^#### SHAPES\./m).slice(1)) {
    const area = part.slice(0, part.indexOf("\n")).trim(), code = [...part.matchAll(/^```.*\n([\s\S]*?)^```/gm)].map((m) => m[1]).join("\n"), fresh = [...namesIn(code)].filter((n) => !all.has(n)), known = out.find((a) => a.generation === 6 && a.area === area);
    if (known) known.names.push(...fresh); else if (fresh.length) out.push({ generation: 6, area, names: fresh });
  }
  return out;
}

function areas7(folder) {
  const found = [];
  for (const file of readdirSync(folder).filter((f) => f.endsWith(".md")).sort()) {
    const text = readFileSync(join(folder, file), "utf8"), parts = file === "page.md" ? text.split(/^#+ /m).slice(1).map((p) => [p.slice(0, p.indexOf("\n")).trim(), p]) : [[file.slice(0, -3), text]];
    for (const [area, body] of parts) {
      const names = new Set();
      for (const m of body.matchAll(/(?<![\w/"])([A-Za-z_]\w*)\(|\.([a-z]\w*)\b(?!\.(?:js|yml|json|md))|export const (\w+)|"(lib\/[\w/]+)"|\b((?:lib|motion|physics|avatar|shape|fx|sound|water|land|light)\/[a-z]\w*)\b/g)) { const name = m[1] ?? m[2] ?? m[3] ?? m[4] ?? m[5]; if (!PLAIN.has(name) && !/^(js|mjs|yml|yaml|json|md|glb|png|mp3|txt|bin|wgsl|co)$/.test(name) && name.length > 1) names.add(name); }
      if (names.size) found.push({ generation: 7, area, names: [...names] });
    }
  }
  return found;
}

export function wordsOf(files) {
  const words = new Map(), add = (word, path, line) => { if (!words.has(word)) words.set(word, [path, line]); };
  for (const [path, text] of files) {
    if (/\.(m?js)$/.test(path)) {
      let ast; try { ast = parse(text, path); } catch { continue; }
      walk(ast, (n) => {
        const line = n.loc?.start.line;
        if (n.type === "Identifier") add(n.name, path, line);
        else if (n.type === "Property" && !n.computed) add(n.key.name ?? String(n.key.value), path, line);
        else if (n.type === "MemberExpression" && !n.computed) add(n.property.name, path, line);
        else if (n.type === "MethodDefinition" || n.type === "PropertyDefinition") add(n.key.name ?? String(n.key.value), path, line);
        else if (n.type === "Literal" && typeof n.value === "string" && n.value.length < 120) { add(n.value, path, line); for (const w of n.value.split(/[^\w/$-]+/)) add(w, path, line); }
        else if (n.type === "TemplateElement") for (const w of n.value.raw.match(/[A-Za-z_$][\w$]*/g) ?? []) add(w, path, line);
      });
    } else text.split("\n").forEach((row, i) => { for (const m of row.matchAll(/([\w$][\w$/-]*)(?=\s*:|[^\w$/-]|$)/g)) add(m[1], path, i + 1); });
  }
  return words;
}

export const sources = (dir, test = false) => list(join(ROOT, dir)).filter((p) => /\.(mjs|wgsl|html|rs)$/.test(p) && (/\.test\.mjs$|\/test\/|tests?\.rs$/.test(p)) === test && !/contract\.mjs$/.test(p)).map((p) => [relative(ROOT, p), readFileSync(p, "utf8")]);
async function gameFiles(dir, generation) {
  const { reach, world, reads } = generation === 6 ? await (await import("../spawn6/convert.mjs")).prepare(dir) : await (await import("./convert.mjs")).prepare(dir, { offline: true });
  const reached = new Set(generation === 6 ? [...reach.paths, ...reads] : reach.paths.filter((p) => world.origin(p) === "game"));
  return list(dir).map((p) => relative(dir, p)).filter((p) => reached.has(p) || (generation === 6 ? /^world\.config\.yaml$|^places\/.*\.(yaml|scene)$|^mods\/[^/]+\/mod\.json$/ : /\.yml$|^world\.config\.yaml$/).test(p)).map((p) => [p, readFileSync(join(dir, p), "utf8")]);
}

const AWAY = "away on purpose", NODE_ONLY = "there, tested in node only", DONE = new Set(["there and tested", NODE_ONLY, AWAY]), STATES = ["there and tested", NODE_ONLY, "there, untested", "partly", "missing", AWAY];

export const onlyNames = (areas) => areas.map((a) => ({ ...a, names: a.names.filter((n) => !STAND_IN.has(n) && !(a.generation === 6 && NO_NAMES[a.area]?.includes(n))) })).filter((a) => a.names.length);

export function owe(rows, owed) {
  const of = (r) => owed.find((o) => o.generation === r.generation && o.area === r.area), open = rows.filter((r) => {
    if (r.missing.length) { r.missing = r.missing.filter((n) => !(of(r)?.built?.includes(n) && r.tried?.includes(n))); if (!r.missing.length) r.state = "there and tested"; else if (r.missing.length < (r.names?.length ?? Infinity)) r.state = "partly"; }
    return r.state !== "there and tested";
  });
  for (const r of open) { const o = of(r); r.part = o?.owner ?? r.part; r.owes = o?.owes ?? ""; if (r.missing.length && r.missing.every((n) => o?.stays?.includes(n))) r.state = AWAY; if (o?.witness && r.state === "there, untested") { r.state = "there and tested"; r.witness = [o.witness]; r.owes = ""; } }
  const needed = (o) => open.some((r) => r.generation === o.generation && r.area === o.area) || o.built;
  for (const r of rows) if (r.state === "there and tested" && r.witness?.length && r.witness.every((p) => p.startsWith("web/spawn6/draw/"))) r.state = NODE_ONLY;
  return { silent: open.filter((r) => !r.owes && r.state !== "there and tested").map((r) => `Spawn ${r.generation}, ${r.area}`), done: owed.filter((o) => !needed(o)).map((o) => `Spawn ${o.generation}, ${o.area}`) };
}

function learn(folder7, folder6) {
  const areas = [...areas7(folder7), ...areas6(folder6)], library = openCached(join(ROOT, "target/spawn-library")), words = wordsOf([...library.paths.keys()].filter((p) => /\.m?js$/.test(p)).flatMap((p) => { try { return [[p, String(library.bytes(p))]]; } catch { return []; } }));
  for (const path of library.paths.keys()) { const bare = path.replace(/\.\w+$/, ""), [head, tail] = bare.split("/"); for (const n of [bare, `lib/${bare}`, ...(head === tail ? [`lib/${head}`] : [])]) if (!words.has(n)) words.set(n, [path, 1]); }
  for (const area of areas) if (area.generation === 7) area.library = area.names.filter((n) => words.has(n));
  const full = onlyNames(areas);
  writeFileSync(NAMES, `[\n${full.map((a) => JSON.stringify(a)).join(",\n")}\n]\n`);
  console.log(`${full.length} areas, ${full.reduce((n, a) => n + a.names.length, 0)} names`);
}

export function judge({ areas, games, runtime, tests }) {
  const spread = new Map();
  for (const a of areas) for (const n of a.names) spread.set(n, (spread.get(n) ?? 0) + 1);
  return areas.map((area) => {
    const g = area.generation, have = runtime[g], own = new Set(area.library ?? []), missing = area.names.filter((n) => !have.has(n) && !own.has(n) && !FROM_BROWSER.has(n)), rare = area.names.filter((n) => spread.get(n) <= 3 && n.length > 3);
    const users = games.filter((game) => game.generation === g).map((game) => ({ name: game.name, names: rare.filter((n) => game.words.has(n)), lacks: missing.filter((n) => game.words.has(n)) })).filter((u) => u.names.length);
    const seen = new Map(); for (const n of area.names) { const at = tests[g].get(n); if (at) seen.set(at[0], (seen.get(at[0]) ?? 0) + 1); }
    const state = missing.length === area.names.length ? "missing" : missing.length ? "partly" : seen.size ? "there and tested" : "there, untested";
    return { ...area, part: partOf(g, area.area), missing, tried: missing.filter((n) => tests[g].has(n)), users, state, witness: [...seen].sort((a, b) => b[1] - a[1]).slice(0, 2).map(([p]) => p) };
  });
}

const saidRows = (said, games) => said.map((row) => ({ ...row, users: games.filter((g) => g.generation === row.generation && g.told[row.feature]).map((g) => `${g.name} (${g.told[row.feature]})`) }));

export function usageOf({ name, generation, files }, areas, said) {
  const words = wordsOf(files), known = [...new Set(areas.filter((a) => a.generation === generation).flatMap((a) => a.names))].filter((n) => words.has(n)).sort(), told = {};
  for (const row of said) if (row.generation === generation) { let n = 0; for (const [path, text] of files) if (!row.files || new RegExp(row.files).test(path)) n += (text.match(new RegExp(row.finds, "gm")) ?? []).length; if (n) told[row.feature] = n; }
  return { name, generation, asked: areas.reduce((n, a) => n + (a.generation === generation ? a.names.length : 0), 0), names: known, told };
}

const cell = (text) => String(text).replaceAll("|", "\\|").replaceAll("\n", " ");
const some = (names, most) => names.length > most ? `${names.slice(0, most).join(", ")} and ${names.length - most} more` : names.join(", ");

export function page(rows, told, games) {
  const total = (g) => rows.reduce((n, r) => n + (r.generation === g ? r.names.length : 0), 0), early = games.filter((g) => (g.asked ?? 0) < total(g.generation));
  const lines = ["# What converted games can use", "", "Written by `node scripts/spawn/capabilities.mjs`; do not edit it by hand. What the games use was read from them with `--read <game folders>` and stands in `scripts/spawn/capabilities.used.json`. A row is one part of a reference. A name of the reference counts as there when the code that carries it over (the runtime of its generation, or for Spawn 7 also the game library, which goes with the site) names it, or when it is the browser's own; a row is tested when a test uses some of its names, which does not prove every one of them. Tested in node only means that every test found for a row is a node test of the drawing: no GPU has shown it as far as this table knows. Away on purpose is what a site cannot or need not have, with the reason beside it. A word can also stand for something else than the reference means, in a game and in the runtime. Only files a game reaches are read. The games' column counts the names of the row that a game uses and that few other rows share.", "", `Games read: ${games.map((g) => `${g.name} (Spawn ${g.generation})`).join(", ")}.`, "", ...(early.length ? [`Read before names were added to this table, so their use of the newest names is not known yet: ${early.map((g) => g.name).join(", ")}.`, ""] : [])];
  for (const g of [7, 6]) {
    const of = rows.filter((r) => r.generation === g), notes = told.filter((r) => r.generation === g), count = (s) => of.filter((r) => r.state === s).length;
    lines.push(`## Spawn ${g}`, "", `${of.length} parts: ${STATES.map((s) => `${count(s)} ${s}`).join(", ")}.`, "");
    if (notes.length) lines.push("### Told by the parts that made them", "", "| Feature | Games using it | State | Witness |", "|---|---|---|---|", ...notes.map((r) => `| ${cell(r.feature)} | ${r.users.join(", ") || "none"} | ${cell(r.state)} | ${cell(r.witness)} |`), "");
    lines.push("### Found by the script", "", "| Feature | Names | Games using it | State | Not there | What is owed | Witness | Owner |", "|---|---|---|---|---|---|---|---|", ...of.map((r) => { const wanted = [...new Set(r.users.flatMap((u) => u.lacks))], rest = r.missing.filter((n) => !wanted.includes(n)); return `| ${cell(r.area)} | ${r.names.length} | ${r.users.map((u) => `${u.name} (${u.names.length})`).join(", ") || "none"} | ${r.state} | ${wanted.length ? `**${cell(some(wanted, 12))}**${rest.length ? "; " : ""}` : ""}${cell(some(rest, 8))} | ${cell(r.owes ?? "")} | ${r.witness.join(", ")} | ${r.part} |`; }), "");
  }
  return lines.join("\n");
}

async function main(argv) {
  if (argv[0] === "--learn") return learn(resolve(argv[1]), resolve(argv[2]));
  const after = (flag) => { const at = argv.indexOf(flag); if (at < 0) return null; const end = argv.findIndex((a, i) => i > at && a.startsWith("--")); return argv.slice(at + 1, end < 0 ? undefined : end); };
  const dirs = after("--read"), missing = after("--missing"), areas = JSON.parse(readFileSync(NAMES, "utf8")), said = JSON.parse(readFileSync(SAID, "utf8"));
  if (argv.length && !dirs && !missing) throw new Error(USAGE);
  if (dirs) {
    const used = [];
    for (const dir of dirs.map((d) => resolve(d))) { const generation = generationOf(dir); used.push(usageOf({ name: basename(dir), generation, files: await gameFiles(dir, generation) }, areas, said)); }
    writeFileSync(USED, `[\n${used.map((u) => JSON.stringify(u)).join(",\n")}\n]\n`);
  }
  if (!existsSync(USED)) throw new Error(`${relative(ROOT, USED)} is not there: write it with --read <game folders>`);
  const games = JSON.parse(readFileSync(USED, "utf8")).map((u) => ({ ...u, words: new Set(u.names) }));
  const runtime = { 6: wordsOf([...sources("web/spawn6"), ...sources("web/spawn/device"), ...sources("scripts/spawn6")]), 7: wordsOf([...sources("web/spawn"), ...sources("scripts/spawn"), ...sources("wasm-spawn")]) };
  const tests = { 6: wordsOf([...sources("web/spawn6", true), ...sources("scripts/spawn6", true)]), 7: wordsOf([...sources("web/spawn", true), ...sources("scripts/spawn", true)]) };
  const rows = judge({ areas, games, runtime, tests }), told = saidRows(said, games), { silent, done } = owe(rows, JSON.parse(readFileSync(OWED, "utf8")));
  if (!missing) { writeFileSync(DOC, page(rows, told, games)); console.log(`${rows.length + told.length} rows in ${relative(ROOT, DOC)}`); if (done.length) console.log(`no longer owed, take out of ${relative(ROOT, OWED)}: ${done.join("; ")}`); if (silent.length) throw new Error(`open, with no sentence in ${relative(ROOT, OWED)}: ${silent.join("; ")}`); return; }
  for (const r of rows) if (!DONE.has(r.state) && (!missing[0] || r.part === missing[0])) { const wanted = [...new Set(r.users.flatMap((u) => u.lacks.map((n) => `${n} (${u.name})`)))]; console.log(`${r.part}, Spawn ${r.generation}, ${r.area}: ${wanted.length ? `a game uses ${some(wanted, 6)}; ` : ""}${r.missing.length} of ${r.names.length} not there: ${some(r.missing, 30)}. ${r.owes}`); }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) try { await main(process.argv.slice(2)); } catch (error) { console.error(error.message); process.exit(1); }
