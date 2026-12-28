import { walk } from "./ast.mjs";
import { SHOWN, standsIn } from "./pictures.mjs";
import { staticName } from "./rules.mjs";

const JOBS = { playerState: "saves made before Spawn 7", savi: "a message to Spawn's agent", voice: "a model's voice" };
const FILES = { upload: "uploads to Spawn's store", save: "saving a file of the game", list: "the list of a folder on Spawn's server", source: "the lines that made a thing" };
const PAGE = { cross: "travel to another game", back: "travel back to another game" };

const isProperty = (module) => module.exports.names.has("schema");

export function hostUses(world, paths, evaluator) {
  const out = [], add = (path, line, what) => out.push({ path, line, what, origin: world.origin(path) });
  for (const path of paths) {
    if (world.origin(path) === "ours") continue;
    const m = world.module(path), job = isProperty(m) ? m.exports.names.get("job") : undefined;
    if (job) { const v = evaluator.try(() => evaluator.exported(path, "job")).value, line = (job.node ?? job.declarator)?.loc?.start.line ?? 1, kinds = v && typeof v === "object" ? Object.keys(v).filter((k) => k in JOBS) : []; for (const k of kinds) add(path, line, JOBS[k]); if (!v || typeof v !== "object") add(path, line, "a job that is made as it runs"); }
    walk(m.ast, (n) => {
      if (n.type !== "CallExpression") return;
      const line = n.loc.start.line, c = n.callee, a = n.arguments[0];
      if (c.type === "MemberExpression" && c.object.type === "Identifier" && !c.object.binding) { const name = staticName(c); if (c.object.name === "files" && name in FILES) add(path, line, FILES[name]); if (c.object.name === "page" && name in PAGE) add(path, line, PAGE[name]); }
      if (c.type === "Identifier" && c.name === "open" && !c.binding && a?.type === "Literal" && String(a.value).startsWith("spawn:") && !/^spawn:(invite|share|settings)/.test(a.value)) add(path, line, `Spawn's own page ${a.value}`);
      if (c.type === "Identifier" && c.name === "on" && !c.binding && a?.type === "Literal" && a.value === "server") add(path, line, "word of Spawn's server");
    });
  }
  return out;
}

export function unheard(world, paths, events) {
  const out = [];
  for (const path of paths) if (world.origin(path) !== "ours") walk(world.module(path).ast, (n) => { if (n.type === "CallExpression" && n.callee.type === "Identifier" && n.callee.name === "on" && !n.callee.binding && n.arguments[0]?.type === "Literal" && !Object.hasOwn(events, n.arguments[0].value)) out.push({ path, line: n.loc.start.line, name: String(n.arguments[0].value) }); });
  return out;
}

export const CLOSED = { gpu: "draw/gpu.mjs" };

export function membersOf(ast, name) {
  for (const s of ast.body) for (const d of s.declaration?.declarations ?? []) if (d.id.name === name && d.init?.type === "ObjectExpression") return new Set(d.init.properties.map((p) => p.key?.name ?? p.key?.value));
  return null;
}

const tolerates = (n) => { const u = n.up; return n.optional || (u?.type === "CallExpression" && u.callee === n && u.optional) || (u?.type === "LogicalExpression" && u.left === n) || (u?.type === "AssignmentExpression" && u.left === n) || (u?.type === "UnaryExpression" && u.operator === "typeof"); };

export function lacking(world, paths, closed) {
  const out = [], seen = new Set();
  for (const path of paths) if (world.origin(path) !== "ours") walk(world.module(path).ast, (n) => {
    if (n.type !== "MemberExpression" || n.computed || n.object.type !== "Identifier" || n.object.binding || !closed.has(n.object.name)) return;
    const what = n.object.name + "." + n.property.name;
    if (closed.get(n.object.name).has(n.property.name) || tolerates(n) || seen.has(what)) return;
    seen.add(what);
    out.push({ path, line: n.loc.start.line, what: what + ": the engine has no such thing" });
  });
  return out;
}

const place = (x) => (x.line ? `${x.path}:${x.line}` : x.path);
const list = (items) => items.map((x) => `- \`${place(x)}\` ${x.what}`).join("\n");
const section = (title, body) => (body ? `## ${title}

${body}

` : "");

const sizeOf = (bytes) => (bytes === null ? "size unknown" : `${(bytes / 1e6).toFixed(2)} MB`);
const treated = (f) => (f.kind === "set" ? "the list of a surface's pictures, which are fetched with it" : f.kind === "file" ? "kept as it is" : `${f.kind === "data" ? "a picture that holds data: lossless" : "a colour picture: lossless or high-quality WebP"}, ${f.halve ? "halved above 2048 pixels a side" : "full size because the code reads its pixels by number"}`);

export function reportText({ game, gaps, hosts, missing, later = [], open, notes, counts }) {
  const own = hosts.filter((h) => h.origin === "game"), kinds = new Map();
  for (const h of hosts) if (h.origin !== "game") { const all = kinds.get(h.what) ?? new Set(); kinds.set(h.what, all.add(h.path)); }
  const stood = later.filter(standsIn).length;
  return `# Conversion of ${game.name}

${gaps.length ? `${gaps.length} thing${gaps.length === 1 ? "" : "s"} the game uses could not be carried over.` : "Everything the game uses was carried over, but for what needs Spawn's own servers."}

`
    + section("This folder holds stand-ins", stood ? `${stood} pictures, models and sounds are plain stand-ins until the pages workflow has fetched the real ones. Judge how the game looks and sounds on the published site, not from this folder.` : "")
    + section("Not carried over", list(gaps))
    + section("Fetched when published", later.length ? `${later.length} files, ${sizeOf(later.reduce((sum, f) => sum + (f.bytes ?? 0), 0))}${later.some((f) => f.bytes === null) ? " and those of unknown size" : ""}, are not part of this repository. The pages workflow fetches them once, checks them, stores them smaller, keeps them in the release "media" and lays them into the site. Until then this folder holds a stand-in, named on each line.\n\n${list(later.map((f) => ({ ...f, what: `${f.names.join(", ")} (${sizeOf(f.bytes)}, ${treated(f)}${f.optional ? ", if its source has it" : ""}). Here: ${f.here === "itself" ? "the file itself, which git leaves out" : f.here === SHOWN ? `${SHOWN}, which git leaves out` : f.here}` })))}` : "")
    + section("Needs a server of Spawn's", (own.length || kinds.size ? "These calls answer as they do on Spawn when its service is away.\n\n" : "") + [list(own), [...kinds].map(([what, all]) => `- ${what}: library files ${[...all].map((p) => `\`${p}\``).join(", ")}`).join("\n")].filter(Boolean).join("\n"))
    + section("Assets the store does not have", list(missing))
    + section("Asset names made as the game runs", list(open))
    + section("Notes", notes.map((n) => `- ${n}`).join("\n"))
    + section("Counts", Object.entries(counts).map(([k, v]) => `- ${k}: ${v}`).join("\n"));
}

export const wantsSql = (world, paths, evaluator) => world.files.has("database.sql") || paths.some((path) => { if (world.origin(path) === "ours" || !isProperty(world.module(path)) || !world.module(path).exports.names.has("job")) return false; const { value } = evaluator.try(() => evaluator.exported(path, "job")); return !value || typeof value !== "object" || "sql" in value; });
