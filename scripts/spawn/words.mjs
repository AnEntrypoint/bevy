import { walk } from "./ast.mjs";

const SHADER = /\bfn\s+\w+\s*\(|->|\bvec[234][fiu]\b|\bf32\b/, HOLE = "\u0001";
const SAYS = /\b(?:struct|alias|const|let|override|var(?:\s*<[^>]*>)?)\s+([A-Za-z_]\w*)/g;
const CALLS = /(?<![\w.@\u0001])([A-Za-z_]\w*)\s*\(/g, TYPES = /(?::|->|<)\s*([A-Za-z_]\w*)/g;
const ENTRY = /(^|_)(fragment|vertex|objectInk|castShadow)$/;

export function shaderWords(module) {
  const says = new Set(), items = [], quoted = new Set();
  const asked = (text) => { const out = new Set(); for (const rule of [CALLS, TYPES]) for (const m of text.matchAll(rule)) out.add(m[1]); return out; };
  const read = (text) => {
    if (!SHADER.test(text)) return;
    const bare = text.replace(/\/\/[^\n]*/g, " ").replace(/\/\*[\s\S]*?\*\//g, " ");
    for (const m of bare.matchAll(SAYS)) says.add(m[1]);
    const parts = bare.split(/\bfn\s+(?=[A-Za-z_\u0001])/);
    items.push({ name: null, asks: asked(parts[0]) });
    for (const part of parts.slice(1)) { const name = part.match(/^[A-Za-z_]\w*(?=\s*\()/)?.[0] ?? null; if (name) says.add(name); items.push({ name, asks: asked(part) }); }
  };
  walk(module.ast, (n) => {
    if (n.type === "TemplateLiteral") read(n.quasis.map((q) => q.value.cooked ?? "").join(HOLE));
    else if (n.type === "Literal" && typeof n.value === "string") { read(n.value); if (/^\w+$/.test(n.value) && !(n.up?.type === "ArrayExpression" && n.up.up?.id?.name === "listed")) quoted.add(n.value); }
    else if (n.type === "MemberExpression" && !n.computed && n.property.name === "wgsl" && n.object.type === "Identifier") says.add(n.object.name);
  });
  return { says, items: items.map((i) => ({ ...i, entry: i.name !== null && (ENTRY.test(i.name) || quoted.has(i.name)) })) };
}
