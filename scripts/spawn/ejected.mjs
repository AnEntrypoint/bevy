import { analyse, parse, walk } from "./ast.mjs";

const EJECTED = /^\/\/ ejected from library\/\S+ of Spawn's build /;

const declared = (ast, name) => ast.body.flatMap((s) => (s.type === "ExportNamedDeclaration" ? s.declaration?.declarations ?? [] : [])).find((d) => d.id.name === name)?.init ?? null;
const keyOf = (p) => p.key?.name ?? p.key?.value;
const field = (object, name) => object.properties?.find((p) => keyOf(p) === name)?.value;

function topNames(ast) {
  const out = new Map();
  for (const s of ast.body) {
    if (s.type === "ImportDeclaration") for (const x of s.specifiers) out.set(x.local.name, { statement: s, specifier: x });
    const d = s.declaration ?? s;
    for (const one of d.declarations ?? (d.id ? [d] : [])) walk(one.id, (n) => { if (n.type === "Identifier") out.set(n.name, { statement: s }); });
  }
  return out;
}

function free(node) {
  const out = new Set();
  walk(node, (n) => { if (n.type === "Identifier" && !n.binding && !(n.up?.type === "Property" && n.up.key === n && !n.up.shorthand) && !(n.up?.type === "MemberExpression" && n.up.property === n && !n.up.computed)) out.add(n.name); else if (n.type === "Identifier" && n.binding && n.binding.scope.up === null) out.add(n.name); });
  return out;
}

export function caughtUp(kept, now, path = "kept.js") {
  const [old, fresh] = [kept, now].map((text) => { const ast = parse(text, path, []); analyse(ast); return ast; });
  const textures = declared(old, "textures"), newer = declared(fresh, "textures"), passes = declared(old, "passes");
  if (textures?.type !== "ObjectExpression" || newer?.type !== "ObjectExpression") return kept;
  const mine = topNames(old), theirs = topNames(fresh), has = new Set(textures.properties.map(keyOf)), imports = new Map(), added = [];
  const brings = (node) => {
    const wanted = [...free(node)].filter((name) => !mine.has(name) && theirs.has(name));
    if (wanted.some((name) => !theirs.get(name).specifier)) return false;
    for (const name of wanted) { const { statement, specifier: x } = theirs.get(name); imports.set(name, "import " + (x.type === "ImportNamespaceSpecifier" ? "* as " + name : x.type === "ImportDefaultSpecifier" ? name : "{ " + (x.imported.name ?? JSON.stringify(x.imported.value)) + " as " + name + " }") + " from " + JSON.stringify(statement.source.value) + ";"); }
    return true;
  };
  for (const p of newer.properties) if (p.type === "Property" && !has.has(keyOf(p)) && brings(p.value)) added.push("Object.assign(textures, { " + now.slice(p.start, p.end) + " });");
  const names = new Set(newer.properties.map(keyOf).filter((name) => !has.has(name)));
  if (passes?.type === "ArrayExpression") for (const pass of declared(fresh, "passes")?.elements ?? []) {
    if (pass?.type !== "ObjectExpression" || !names.has(field(pass, "target")?.value)) continue;
    const shader = field(pass, "shader")?.value;
    if (typeof shader === "string" && new RegExp("\\bfn\\s+" + shader + "\\s*\\(").test(kept) && brings(pass)) added.push("passes.push(" + now.slice(pass.start, pass.end) + ");");
  }
  return added.length ? [kept, ...imports.values(), ...added, ""].join("\n") : kept;
}

export async function catchUp(world) {
  const ejected = [...world.files].filter((path) => /\.m?js$/.test(path) && world.library.has(world.librarySource(path)) && EJECTED.test(world.text(path)));
  await world.library.need(ejected.map((path) => world.librarySource(path)));
  for (const path of ejected) {
    const kept = world.text(path), made = caughtUp(kept, world.library.bytes(world.librarySource(path)).toString("utf8"), path);
    if (made !== kept) world.amended.set(path, Buffer.from(made));
  }
}
