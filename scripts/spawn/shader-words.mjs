import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { patternIds, walk } from "./ast.mjs";

const DRAW = new URL("../../web/spawn/draw/", import.meta.url);
const PROVIDED = /(?:["`;}]\s*)(?:fn|struct|const|override|alias|var(?:\s*<[^<>]*>)?)\s+(\w+_)\b|\bname === "(\w+_)"/g;
export const NEVER_LINKED = ["ReverseDepth_", "flowMs_", "roundWay_", "storedPaint_"];

const SUFFIXED = /(_uv|_next|_list|_said|_asked|_at|_tap|_camera)_?$|_$(?<=_said|_asked)/;
const SHADER = /\b(fn|struct|const|var|let|override|alias)\b/;
let engine = null;

export function engineWords() {
  if (engine) return engine;
  engine = new Set();
  for (const file of readdirSync(fileURLToPath(DRAW))) {
    if (!/\.mjs$/.test(file) || /\.test\./.test(file)) continue;
    for (const found of readFileSync(new URL(file, DRAW), "utf8").matchAll(PROVIDED)) engine.add(found[1] ?? found[2]);
  }
  return engine;
}

export function shaderTexts(ast) {
  const out = [];
  walk(ast, (node) => {
    const text = node.type === "TemplateLiteral" ? node.quasis.map((q) => q.value.cooked ?? "").join("\u0001") : node.type === "Literal" && typeof node.value === "string" ? node.value : null;
    if (text !== null && SHADER.test(text)) out.push({ text, line: node.loc.start.line });
  });
  return out;
}

const BUILT = /\b(?:fn|struct|const|let|override|alias|var(?:\s*<[^<>]*>)?)\s+([\w\u0001]*\u0001[\w\u0001]*)/g;
const DECLARED = /\b(?:fn|struct|const|let|override|alias|var(?:\s*<[^<>]*>)?)\s+(\w+_)\b|\b(\w+_)\s*:/g;
const USED = /(?<![.\w])[A-Za-z]\w*_\b(?!\s*:)/g;
const NAMED = /^\w+_$/;
const OPTIONAL = /\b(\w+_)_(?:said|asked)\b/g;
const COMMENT = /\/\/[^\n]*|\/\*[\s\S]*?\*\//g;

const bound = (node) => (node.type === "FunctionDeclaration" ? [node.id?.name] : node.type === "VariableDeclarator" ? patternIds(node.id).map((id) => id.name) : node.type === "Property" && !node.computed ? [node.key.name ?? node.key.value] : []).filter((id) => typeof id === "string");

export function unsaidWords(modules) {
  const declared = new Set(), used = new Map(), shapes = new Set();
  for (const { path, ast } of modules) {
    walk(ast, (node) => {
      if (node.type === "Literal" && typeof node.value === "string" && NAMED.test(node.value)) declared.add(node.value);
      for (const id of bound(node)) if (NAMED.test(id)) declared.add(id);
    });
    for (const { text, line } of shaderTexts(ast)) {
      const bare = text.replace(COMMENT, "");
      for (const found of bare.matchAll(DECLARED)) declared.add(found[1] ?? found[2]);
      for (const found of bare.matchAll(OPTIONAL)) declared.add(found[1]);
      for (const found of bare.matchAll(BUILT)) if (found[1].replaceAll("\u0001", "").length > 1) shapes.add("^" + found[1].replaceAll("\u0001", "\\w*") + "$");
      for (const found of bare.matchAll(USED)) if (!used.has(found[0])) used.set(found[0], { path, line });
    }
  }
  const known = engineWords(), made = [...shapes].map((shape) => new RegExp(shape));
  return [...used].filter(([name]) => !declared.has(name) && !known.has(name) && !SUFFIXED.test(name) && !made.some((one) => one.test(name))).map(([name, where]) => ({ name, ...where }));
}
