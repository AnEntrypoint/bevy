import { posix } from "node:path";
import { walk } from "../spawn/ast.mjs";
import { literal } from "../spawn/literal.mjs";
import { Edits, relative, stripComments } from "../spawn/rewrite.mjs";
import { patternOf } from "./reach.mjs";
import { isData } from "./tree.mjs";

export const out = (path) => `game/world/${path}${isData(path) ? ".mjs" : ""}`;

export function scriptModule(tree, path, builtinFile) {
  const m = tree.module(path), edits = new Edits(m.text), at = out(path);
  stripComments(edits, m.comments, m.text);
  const link = (n) => {
    const spec = n.source.value, to = /^builtin\//.test(spec) ? builtinFile(spec.slice(8)) : tree.resolve(spec, path);
    if (!to) return;
    const said = JSON.stringify(relative(at, /^builtin\//.test(spec) ? to : out(to)));
    edits.replace(n.source.start, n.source.end, said);
    if (n.type !== "ImportExpression" && n.attributes?.length) edits.replace(n.source.end, n.attributes.at(-1).end + m.text.slice(n.attributes.at(-1).end).indexOf("}") + 1, "");
    if (n.type === "ImportExpression" && n.options) edits.replace(n.source.end, n.options.end, "");
  };
  walk(m.ast, (n) => {
    if (n.type === "ImportExpression" && n.source.type !== "Literal") {
      const pattern = patternOf(n.source), bare = !/^\\\.{1,2}/.test(pattern), data = /\\\.(ya?ml|json)$/.test(pattern);
      if (bare || data) { edits.before(n.source, bare ? `${JSON.stringify(relative(at, "game/world/x").replace(/x$/, ""))}+String(` : "(", 1); edits.after(n.source, `)${bare ? '.replace(/^\\/+/,"")' : ""}${data ? '+".mjs"' : ""}`, 1); }
      return undefined;
    }
    if ((n.type === "ImportDeclaration" || n.type === "ExportNamedDeclaration" || n.type === "ExportAllDeclaration" || n.type === "ImportExpression") && n.source) link(n);
    return undefined;
  });
  return edits.done();
}

export function dataModule(value, names = new Set()) {
  const own = [...names].filter((k) => value !== null && typeof value === "object" && Object.hasOwn(value, k) && /^[A-Za-z_$][\w$]*$/.test(k));
  return `const data = ${literal(value)};\nexport default data;\n${own.map((k) => `export const ${k} = data.${k};\n`).join("")}`;
}

export function cleanText(tree, path) {
  const text = tree.text(path);
  if (!/\.(ya?ml|scene)$/.test(path)) return text;
  const bare = text.replace(/^[ \t]*#.*$/gm, "");
  try { const plain = tree.data(path), again = tree.dataOf(bare, path); return JSON.stringify(plain.value) === JSON.stringify(again.value) ? bare : text; } catch { return text; }
}

export function gameModule({ game, reach, tree, templates, reads, texts }) {
  const file = (path) => JSON.stringify(`./${posix.relative("game", out(path))}`), text = JSON.stringify;
  return `import site from "./site.mjs";
import { cdnName, scriptPath } from "../spawn6/read/shape.mjs";
const here = new URL("./world/", import.meta.url), home = new URL("../", import.meta.url), files = ${text(texts)}, held = new Set(files);
const address = (path) => new URL(path.split("/").map(encodeURIComponent).join("/"), here).href;
const media = (ref) => { const name = String(ref).replace(/[?#].*$/, ""), at = site.media[cdnName(name) ?? scriptPath(name)]; return at ? new URL(at, home).href : null; };
media.names = site.media;
media.previews = site.previews;
const scripts = {
${reach.scripts.map((path) => `${text(path)}: () => import(${file(path)})`).join(",\n")}
};
export default {
generation: "6", id: site.id, build: site.build, name: site.name, description: site.description,
config: ${literal(game.config)},
places: {
${Object.entries(game.places).map(([place, { config, rows }]) => `${text(place)}: { config: ${literal(config)}, rows: [\n${rows.map((row) => literal(row)).join(",\n")}\n] }`).join(",\n")}
},
lines: ${literal(game.lines)},
templates: {
${Object.entries(templates).map(([key, spec]) => `${text(key)}: ${spec}`).join(",\n")}
},
scripts, load: scripts,
hooks: {
${reach.scripts.map((path) => `${text(path)}: ${text([...tree.exportNames(path)])}`).join(",\n")}
},
order: ${text(reach.order.filter((path) => reach.scripts.includes(path)))},
sims: ${literal(game.sims)},
ui: ${literal(game.ui)},
db: ${text(game.db)},
mods: ${literal(game.mods)},
files, reads: ${text(reads)},
assets: ${literal(game.assets)},
base: here.href, url: address,
fileUrl: (path) => (held.has(scriptPath(path)) ? address(scriptPath(path)) : null),
read: async (path) => { const name = scriptPath(path); if (!held.has(name)) return null; const answer = await fetch(address(name)); if (!answer.ok) throw new Error(\`\${name}: HTTP \${answer.status}\`); return answer.text(); },
media,
};
`;
}
