import { posix } from "node:path";
import { analyse, exportsOf, parse, walk } from "./ast.mjs";
import { exportsRead } from "../../web/spawn/core/contract.mjs";
import { DRAW_EXPORTS, PROPERTY_EXPORTS } from "./reach.mjs";

const EJECTED = /^\/\/ ejected from library\/\S+ of Spawn's build /;
const ENGINE_READS = new Set([...Object.keys(exportsRead), ...PROPERTY_EXPORTS, ...DRAW_EXPORTS]);

const declared = (ast, name) => ast.body.flatMap((s) => (s.type === "ExportNamedDeclaration" ? s.declaration?.declarations ?? [] : [])).find((d) => d.id.name === name)?.init ?? null;
const keyOf = (p) => p.key?.name ?? p.key?.value;
const field = (object, name) => object.properties?.find((p) => keyOf(p) === name)?.value;

function topNames(ast) {
  const out = new Map();
  for (const s of ast.body) {
    if (s.type === "ImportDeclaration") for (const x of s.specifiers) out.set(x.local.name, { statement: s, specifier: x });
    const d = s.declaration ?? s;
    for (const one of d.declarations ?? (d.id ? [d] : [])) walk(one.id, (n) => { if (n.type === "Identifier") out.set(n.name, { statement: s, declarator: d.declarations ? one : null, kind: d.kind }); });
  }
  return out;
}

function free(node) {
  const out = new Set();
  walk(node, (n) => { if (n.type === "Identifier" && !n.binding && !(n.up?.type === "Property" && n.up.key === n && !n.up.shorthand) && !(n.up?.type === "MemberExpression" && n.up.property === n && !n.up.computed)) out.add(n.name); else if (n.type === "Identifier" && n.binding && n.binding.scope.up === null) out.add(n.name); });
  return out;
}

const importLine = (name, { statement, specifier: x }) => "import " + (x.type === "ImportNamespaceSpecifier" ? "* as " + name : x.type === "ImportDefaultSpecifier" ? name : "{ " + (x.imported.name ?? JSON.stringify(x.imported.value)) + " as " + name + " }") + " from " + JSON.stringify(statement.source.value) + ";";

function lackingExports(old, fresh, now, mine, theirs, imports) {
  const held = exportsOf(old), todays = exportsOf(fresh), lines = [], taken = new Set();
  const need = (name) => {
    if (mine.has(name) || taken.has(name) || !theirs.has(name)) return true;
    const found = theirs.get(name), { statement, specifier, declarator, kind } = found;
    if (specifier) { taken.add(name); imports.set(name, importLine(name, found)); return true; }
    const node = declarator ?? statement.declaration ?? statement, names = [];
    walk(declarator?.id ?? node.id, (n) => { if (n.type === "Identifier") names.push(n.name); });
    if (names.some((one) => mine.has(one))) return false;
    for (const one of names) taken.add(one);
    if (![...free(node)].every(need)) return false;
    lines.push(declarator ? kind + " " + now.slice(node.start, node.end) + ";" : now.slice(node.start, node.end));
    return true;
  };
  for (const source of todays.stars) if (!held.stars.includes(source)) lines.push("export * from " + JSON.stringify(source) + ";");
  for (const [name, e] of todays.names) {
    if (held.names.has(name) || ENGINE_READS.has(name)) continue;
    if (e.from !== undefined) lines.push("export " + (e.imported === "*" ? "* as " + name : "{ " + e.imported + " as " + name + " }") + " from " + JSON.stringify(e.from) + ";");
    else if (e.value) { if ([...free(e.value)].every(need)) lines.push(now.slice(e.node.start, e.node.end)); }
    else if (need(e.local)) lines.push("export { " + e.local + " as " + name + " };");
  }
  for (const name of taken) mine.set(name, {});
  return lines;
}

export function caughtUp(kept, now, path = "kept.js") {
  const [old, fresh] = [kept, now].map((text) => { const ast = parse(text, path, []); analyse(ast); return ast; });
  const mine = topNames(old), theirs = topNames(fresh), imports = new Map(), added = lackingExports(old, fresh, now, mine, theirs, imports);
  const textures = declared(old, "textures"), newer = declared(fresh, "textures"), passes = declared(old, "passes");
  const brings = (node) => {
    const wanted = [...free(node)].filter((name) => !mine.has(name) && theirs.has(name));
    if (wanted.some((name) => !theirs.get(name).specifier)) return false;
    for (const name of wanted) imports.set(name, importLine(name, theirs.get(name)));
    return true;
  };
  if (textures?.type === "ObjectExpression" && newer?.type === "ObjectExpression") {
    const has = new Set(textures.properties.map(keyOf)), names = new Set(newer.properties.map(keyOf).filter((name) => !has.has(name)));
    for (const p of newer.properties) if (p.type === "Property" && !has.has(keyOf(p)) && brings(p.value)) added.push("Object.assign(textures, { " + now.slice(p.start, p.end) + " });");
    if (passes?.type === "ArrayExpression") for (const pass of declared(fresh, "passes")?.elements ?? []) {
      if (pass?.type !== "ObjectExpression" || !names.has(field(pass, "target")?.value)) continue;
      const shader = field(pass, "shader")?.value;
      if (typeof shader === "string" && new RegExp("\\bfn\\s+" + shader + "\\s*\\(").test(kept) && brings(pass)) added.push("passes.push(" + now.slice(pass.start, pass.end) + ");");
    }
  }
  return added.length ? [kept, ...imports.values(), ...added, ""].join("\n") : kept;
}

const bufferNames = (text, path) => (declared(parse(text, path, []), "buffers")?.properties ?? []).map(keyOf);
const variable = (text, name) => new RegExp("var\\s*(?:<[^>]*>)?\\s+" + name + "\\s*:[^;`]*;").exec(text)?.[0] ?? null;
const word = (name) => new RegExp("\\b" + name + "\\b");

function functions(text) {
  const out = new Map();
  for (const m of text.matchAll(/^fn\s+(\w+)\s*\(/gm)) {
    let open = text.indexOf("{", m.index), depth = 0, end = open;
    for (; end >= 0 && end < text.length; end++) { if (text[end] === "{") depth++; else if (text[end] === "}" && --depth === 0) break; }
    if (end >= 0 && end < text.length) out.set(m[1], { start: m.index, end: end + 1, text: text.slice(m.index, end + 1) });
  }
  return out;
}

export function rebound(kept, now, provided) {
  const lost = [...kept.matchAll(/var\s*<\s*(?:uniform|storage)[^>]*>\s*(\w+)\s*:/g)].map((m) => m[1]).filter((name) => !provided.has(name) && !variable(now, name));
  if (!lost.length) return kept;
  const mine = functions(kept), theirs = functions(now), stale = new Set(lost);
  for (let grew = true; grew;) { grew = false; for (const [name, f] of mine) if (!stale.has(name) && [...stale].some((one) => word(one).test(f.text))) { stale.add(name); grew = true; } }
  const gone = [...lost, ...[...stale].filter((name) => !theirs.has(name))];
  const swaps = [...mine].filter(([name]) => stale.has(name) && theirs.has(name)).map(([name, f]) => ({ ...f, to: theirs.get(name).text }))
    .filter((s) => gone.some((one) => word(one).test(s.text)) && !s.to.includes("${") && !s.text.includes("${") && s.text !== s.to);
  const added = new Set();
  let out = kept;
  for (const s of swaps.sort((a, b) => b.start - a.start)) {
    const needs = [...now.matchAll(/var\s*<\s*(?:uniform|storage)[^>]*>\s*(\w+)\s*:/g)].map((m) => m[1]).filter((name) => word(name).test(s.to) && !variable(kept, name) && !added.has(name));
    for (const name of needs) added.add(name);
    out = out.slice(0, s.start) + needs.map((name) => variable(now, name) + "\n").join("") + s.to + out.slice(s.end);
  }
  return out;
}

async function providedBeside(world, path, kept) {
  const names = new Set(), beside = [...kept.matchAll(/(?:from|import)\s+["'](\.{1,2}\/[^"']+)["']/g)].map((m) => posix.join(posix.dirname(path), m[1]));
  const theirs = beside.filter((one) => !world.files.has(one) && world.library.has(world.librarySource(one)));
  await world.library.need(theirs.map((one) => world.librarySource(one)));
  for (const one of theirs) for (const name of bufferNames(world.library.bytes(world.librarySource(one)).toString("utf8"), one)) names.add(name);
  for (const one of world.files) if (/\.m?js$/.test(one) && /\bbuffers\b/.test(world.text(one))) try { for (const name of bufferNames(world.text(one), one)) names.add(name); } catch {}
  return names;
}

export async function catchUp(world) {
  const ejected = [...world.files].filter((path) => /\.m?js$/.test(path) && world.library.has(world.librarySource(path)) && EJECTED.test(world.text(path)));
  await world.library.need(ejected.map((path) => world.librarySource(path)));
  for (const path of ejected) {
    const kept = world.text(path), now = world.library.bytes(world.librarySource(path)).toString("utf8"), made = caughtUp(rebound(kept, now, await providedBeside(world, path, kept)), now, path);
    if (made !== kept) world.amended.set(path, Buffer.from(made));
  }
}
