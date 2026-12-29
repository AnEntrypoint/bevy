import { isFunction, walk } from "./ast.mjs";
import { buffersOf } from "./buffers.mjs";
import { catchUp } from "./ejected.mjs";
import { Evaluator, Unknown } from "./evaluate.mjs";
import { INPUT, PROPERTY_EXPORTS, Reach } from "./reach.mjs";
import { pageModule, threadModule } from "./rewrite.mjs";
import { Rules } from "./rules.mjs";
import { Refused, Translator } from "./wgsl.mjs";
import { propertyOf } from "./world.mjs";
import { NotData, literal } from "./literal.mjs";

export const BROWSER = new Set(("window self globalThis location history performance console crypto fetch URL URLSearchParams Blob File FileReader FormData Headers Request Response AbortController AbortSignal Event EventTarget CustomEvent MessageChannel MessagePort BroadcastChannel ImageData ImageBitmap OffscreenCanvas " +
  "Image Path2D DOMMatrix DOMPoint DOMRect CanvasRenderingContext2D OffscreenCanvasRenderingContext2D requestAnimationFrame cancelAnimationFrame setTimeout clearTimeout setInterval clearInterval queueMicrotask structuredClone matchMedia devicePixelRatio innerWidth innerHeight screen postMessage onmessage onerror close " +
  "AudioWorkletNode AudioWorkletProcessor AudioParam AudioBuffer GainNode sampleRate currentFrame currentTime registerProcessor OfflineAudioContext VideoDecoder VideoEncoder EncodedVideoChunk VideoFrame ImageDecoder AudioDecoder AudioData EncodedAudioChunk ImageCapture MediaStream MediaRecorder Notification " +
  "GPUBufferUsage GPUTextureUsage GPUShaderStage GPUMapMode GPUColorWrite GPUDevice GPUTexture GPUBuffer SharedArrayBuffer Atomics WebAssembly CompressionStream DecompressionStream TextDecoderStream ReadableStream WritableStream TransformStream PointerEvent KeyboardEvent MouseEvent WheelEvent Element HTMLElement Node getComputedStyle " +
  "arguments undefined NaN Infinity WeakRef FinalizationRegistry Iterator Intl Segmenter requestIdleCallback cancelIdleCallback reportError isSecureContext speechSynthesis SpeechSynthesisUtterance OscillatorNode ConstantSourceNode MediaElementAudioSourceNode").split(" "));

const template = (text) => "`" + text.replace(/[\\`]/g, "\\$&").replace(/\$\{/g, "\\${").replace(/\u0001([\w$]+)\u0002/g, "${$1}") + "`";

const WEAK = new Set(["WeakMap", "WeakSet", "WeakRef"]);

export async function build({ world, game, names, rewriteFrom, out, threadOut }) {
  await catchUp(world);
  const evaluator = new Evaluator(world), report = [], unknown = [];
  const reach = await new Reach(world, evaluator, { tools: game.tools, given: game.given }).run();
  report.push(...reach.problems);
  const pages = reach.paths.filter((p) => world.origin(p) !== "ours"), files = new Map();

  const properties = {}, types = {}, typeFields = {}, facts = new Map();
  for (const path of reach.paths) {
    const exports = world.origin(path) === "ours" ? new Set() : world.exportNames(path), own = world.module(path).exports.names;
    const step = own.has("step") ? stepOf(world, path) : null;
    const scope = Object.keys(game.parts).filter((folder) => game.parts[folder].includes(path));
    facts.set(path, { ...(scope.length ? { scope: scope[0] } : {}), ...(step ? { step } : {}), ...(world.origin(path) === "game" ? { game: true } : {}) });
    if (own.has("value")) {
      const v = evaluator.try(() => evaluator.exported(path, "value")).value;
      if (v && typeof v === "object") for (const [name, fields] of Object.entries(v)) { types[name] = fields; typeFields[name] = { input: path === INPUT, fields }; }
    }
    if (!PROPERTY_EXPORTS.some((k) => exports.has(k)) && !exports.has("mesh") && !exports.has("shader") && !exports.has("model") && step !== "each") continue;
    const p = { path, ...(reach.eager.has(path) ? {} : { later: true }) }, dynamic = [];
    for (const k of PROPERTY_EXPORTS) {
      if (!exports.has(k)) continue;
      const got = evaluator.try(() => evaluator.exported(path, k));
      if (typeof got.value === "function" && !exports.has("schema")) continue;
      if (got.error || typeof got.value === "function") { dynamic.push(k); if (k === "schema" || k === "starts") report.push({ path, line: lineOf(world, path, k), what: `${k} cannot be read before the file runs: ${got.error?.message ?? "a function"}` }); continue; }
      try { literal(got.value); p[k] = got.value; } catch (error) { if (!(error instanceof NotData || error instanceof Unknown)) throw error; dynamic.push(k); }
    }
    if (reach.drawsSized(path) && !dynamic.includes("requires")) p.requires = reach.required(path);
    if (dynamic.length) p.dynamic = dynamic;
    if (Object.keys(p).filter((k) => k !== "path" && k !== "later").length === 0 && !["mesh", "shader", "model"].some((k) => exports.has(k)) && step !== "each") continue;
    properties[propertyOf(path)] = p;
  }
  for (const p of Object.values(properties)) if (p.schema && typeof p.schema === "object" && !Array.isArray(p.schema)) { const inputs = Object.entries(p.schema).filter(([, t]) => typeFields[typeof t === "string" ? t.replace(/\[.*$/, "") : t?.is]?.input).map(([k]) => k); if (inputs.length) p.inputs = inputs; }


  const wgsl = shaders(world, evaluator, reach.paths, report);
  const rules = new Rules(world, pages, properties, typeFields), turns = rules.settle();
  for (const path of pages) files.set(out(path), pageModule({ world, path, names, rewrites: rewriteFrom, rules, facts: facts.get(path), out, report, unknown, browser: BROWSER, wgsl: wgsl.get(path) ?? [], brings: (to) => reach.brings(to) }));
  for (const path of reach.paths) if (world.origin(path) === "ours") files.set(out(path), threadModule({ world, path, names: {}, out, report, provider: "", wgsl: wgsl.get(path) ?? [] }));

  const threadNames = Object.fromEntries(Object.entries(names).filter(([name]) => !WEAK.has(name)));
  const plain = Object.create(world, { replaced: { value: new Map([...world.replaced].filter(([, r]) => r.library || r.adds)) }, modules: { value: new Map() }, known: { value: new Map() }, names: { value: new Map() } }), threadFiles = new Set();
  for (const [root, set] of reach.threads) {
    for (const p of set) threadFiles.add(p);
    if (!files.has(out(root))) files.set(out(root), `import${JSON.stringify(relativeOf(out(root), "spawn/device/canvases.mjs"))};\nimport${JSON.stringify(relativeOf(out(root), "spawn/device/started.mjs"))};\nimport${JSON.stringify(relativeOf(out(root), threadOut(root)))};\n`); else report.push({ path: root, line: 1, what: "a thread's file that the page imports too: it would run twice" });
  }
  await world.library.need([...threadFiles].filter((path) => plain.origin(path) === "library").map((path) => plain.librarySource(path)));
  for (const path of threadFiles) files.set(threadOut(path), threadModule({ world: plain, path, names: threadNames, out: threadOut, report, provider: "device/worker.mjs" }));
  for (const [root, set] of reach.worklets) files.set(out(root), bundle(world, root, set, report));
  return { evaluator, reach, rules, turns, properties, types, facts, files, report, unknown, threadFiles };
}

const relativeOf = (from, to) => { const a = from.split("/").slice(0, -1), b = to.split("/"); while (a.length && a[0] === b[0]) { a.shift(); b.shift(); } return (a.length ? "../".repeat(a.length) : "./") + b.join("/"); };

export function lineOf(world, path, name) { const e = world.module(path).exports.names.get(name), n = e?.node ?? e?.declarator ?? e?.value; return n?.loc?.start.line ?? 1; }

function stepOf(world, path) {
  const d = world.definition(path, "step"), fn = d?.node ?? (d?.binding?.kind === "function" ? d.binding.node : d?.binding?.declarator?.init);
  if (!fn || !isFunction(fn)) return "tool";
  const first = fn.params[0], name = first?.type === "Identifier" ? first.name : first?.type === "AssignmentPattern" ? first.left.name : null;
  return fn.params.length > 1 || (first && name !== "dt") ? "each" : "tool";
}

function shaders(world, evaluator, paths, report) {
  const out = new Map(), uses = new Map(), raw = new Map(), translator = new Translator(evaluator, buffersOf(world, evaluator));
  for (const path of paths) {
    if (world.origin(path) === "ours") continue;
    const words = [];
    raw.set(path, words);
    walk(world.module(path).ast, (n) => {
      if (n.type === "TemplateElement") words.push(n.value.cooked ?? ""); else if (n.type === "Literal" && typeof n.value === "string") words.push(n.value);
      if (n.type !== "MemberExpression" || n.computed || n.property.name !== "wgsl") return;
      const line = n.loc.start.line;
      if (n.up?.type === "AssignmentExpression" && n.up.left === n) return;
      if (n.object.type !== "Identifier" || !n.object.binding) return void report.push({ path, line, what: "the .wgsl of something that is not a function's name" });
      if (n.object.binding.kind === "param") return;
      const d = world.binding(path, n.object.binding), key = d?.binding && `${d.path}\n${d.binding.name}`;
      if (!d?.binding || d.binding.scope.up !== null) return void report.push({ path, line, what: `${n.object.name}.wgsl: the function is not at the top of a file` });
      if (uses.has(key)) return void uses.get(key).users.add(path);
      uses.set(key, { d, users: new Set([path]) });
    });
  }
  const asks = (path, name) => { const text = raw.get(path).join("\n"); return new RegExp(`(?<![\\w.])(?<!fn\\s+)${name}\\s*\\(`).test(text) && !new RegExp(`\\bfn\\s+${name}\\s*\\(`).test(text); };
  for (const { d, users } of uses.values()) {
    const module = evaluator.module(d.path), got = evaluator.try(() => evaluator.read(d.binding, module.frame));
    if (got.error) { report.push({ path: d.path, line: d.binding.id.loc.start.line, what: `${d.binding.name}.wgsl: ${got.error.message}` }); continue; }
    if (typeof got.value !== "function") continue;
    translator.root = { scope: module.source.scopes.top };
    try {
      const made = translator.text(got.value, d.binding.name), named = made.brought.filter(([name], i, all) => all.findIndex(([n]) => n === name) === i && [...users].some((path) => asks(path, name))).map(([name, fn]) => translator.text(fn, name));
      const text = template([made, ...named].map((t) => t.text).join("\n")), node = d.binding.node ?? d.binding.declarator;
      let statement = node; while (statement.up && statement.up.type !== "Program") statement = statement.up;
      const list = out.get(d.path) ?? []; out.set(d.path, list);
      list.push([d.binding.name, text, { kind: d.binding.kind, statement, runtime: [made, ...named].some((t) => [].concat(t.runtime ?? []).length > 0) }]);
    } catch (error) { if (!(error instanceof Refused)) throw error; report.push({ path: d.path, line: error.node?.loc?.start.line ?? d.binding.id.loc.start.line, what: `${d.binding.name}.wgsl: ${error.message}` }); }
  }
  return out;
}

function bundle(world, root, set, report) {
  const order = [], seen = new Set();
  const visit = (path) => { if (seen.has(path)) return; seen.add(path); for (const s of world.module(path).ast.body) if (s.source) { const to = world.resolve(s.source.value, path); if (to) visit(to); } order.push(path); };
  visit(root);
  let text = "const $w={};\n";
  for (const path of order) {
    const m = world.module(path), edits = new (class { constructor() { this.items = []; } replace(from, to, s) { this.items.push([from, to, s]); } })(), tail = [], locals = [];
    for (const c of m.comments) edits.replace(c.start, c.end, " ");
    for (const s of m.ast.body) {
      if (s.type === "ImportDeclaration") {
        const to = world.resolve(s.source.value, path), from = `$w[${JSON.stringify(to)}]`, star = s.specifiers.find((x) => x.type === "ImportNamespaceSpecifier"), named = s.specifiers.filter((x) => x !== star);
        locals.push(...(star ? [`const ${star.local.name}=${from};`] : []), ...(named.length ? [`const {${named.map((x) => `${x.type === "ImportDefaultSpecifier" ? "default" : x.imported.name}:${x.local.name}`).join(",")}}=${from};`] : []));
        edits.replace(s.start, s.end, "");
      } else if (s.type === "ExportNamedDeclaration" && s.declaration) edits.replace(s.start, s.declaration.start, "");
      else if (s.type === "ExportNamedDeclaration") { if (s.source) { const to = world.resolve(s.source.value, path); for (const x of s.specifiers) tail.push(`${JSON.stringify(x.exported.name)}:$w[${JSON.stringify(to)}].${x.local.name}`); } edits.replace(s.start, s.end, ""); }
      else if (s.type === "ExportAllDeclaration" || s.type === "ExportDefaultDeclaration") report.push({ path, line: s.loc.start.line, what: "export * or a default export in a sound thread" });
    }
    for (const [name, e] of m.exports.names) if (e.from === undefined && e.local) tail.push(`get ${name}(){return ${e.local}}`);
    edits.items.sort((a, b) => a[0] - b[0]);
    let body = "", on = 0; for (const [from, to, s] of edits.items) { if (from < on) continue; body += m.text.slice(on, from) + s; on = to; } body += m.text.slice(on);
    text += `$w[${JSON.stringify(path)}]=(()=>{${locals.join("")}${body}
return{${tail.join(",")}};})();
`;
  }
  return text;
}
