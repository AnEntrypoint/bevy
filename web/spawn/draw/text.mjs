export const isName = (word) => word !== undefined && word !== "" && kindAt(word, 0) === 1;

const CLASS = new Uint8Array(128); for (let c = 0; c < 128; c++) CLASS[c] = c === 95 || (c > 64 && c < 91) || (c > 96 && c < 123) ? 1 : c > 47 && c < 58 ? 2 : 0;
const kindAt = (text, i) => { const c = text.charCodeAt(i); return c < 128 ? CLASS[c] : 0; };
const isPower = (c, hex) => c === 112 || c === 80 || (!hex && (c === 101 || c === 69));
function markAt(text, i) {
  const c = text.charCodeAt(i), next = text.charCodeAt(i + 1);
  if (c === 60 && next === 60) return text.charCodeAt(i + 2) === 61 ? 3 : 2;
  if (c === 62 && next === 62) return 1;
  if (next === 61) return c === 61 || c === 33 || c === 60 || c === 62 || c === 43 || c === 45 || c === 42 || c === 47 || c === 37 || c === 38 || c === 124 || c === 94 ? 2 : 1;
  return (c === 45 && next === 62) || (c === next && (c === 38 || c === 124 || c === 43 || c === 45)) ? 2 : 1;
}

export function words(text) {
  const out = [], lines = [], n = text.length;
  let i = 0, line = 1;
  while (i < n) {
    const c = text.charCodeAt(i);
    if (c === 10) { line++; i++; continue; }
    if (c === 32 || c === 9 || c === 13) { i++; continue; }
    if (c === 47 && text.charCodeAt(i + 1) === 47) { i = text.indexOf("\n", i); if (i < 0) i = n; continue; }
    if (c === 47 && text.charCodeAt(i + 1) === 42) {
      let deep = 1; i += 2;
      while (i < n && deep > 0) {
        const d = text.charCodeAt(i), next = text.charCodeAt(i + 1);
        if (d === 10) line++;
        if (d === 47 && next === 42) { deep++; i += 2; } else if (d === 42 && next === 47) { deep--; i += 2; } else i++;
      }
      continue;
    }
    const from = i, kind = c < 128 ? CLASS[c] : 0;
    if (kind === 1) { do i++; while (i < n && kindAt(text, i) !== 0); }
    else if (kind === 2 || (c === 46 && kindAt(text, i + 1) === 2)) {
      const hex = c === 48 && (text.charCodeAt(i + 1) | 32) === 120;
      if (hex) i += 2;
      while (i < n) { const d = text.charCodeAt(i); if (kindAt(text, i) === 0 && d !== 46 && !((d === 43 || d === 45) && isPower(text.charCodeAt(i - 1), hex))) break; i++; }
    } else i += markAt(text, i);
    out.push(text.slice(from, i)); lines.push(line);
  }
  return { words: out, lines };
}

const TIGHT_AFTER = new Set(["(", "[", ".", "@", "!", "~"]), TIGHT_BEFORE = new Set([")", "]", ".", ",", ";", ":", "(", "["]);

const ENDS_TEMPLATE = new Set([";", "{", "}", "=", ":", "&&", "||", "+=", "-=", "*=", "/="]);
function readsAsTemplate(list, at) {
  let deep = 0;
  for (let i = at + 1; i < list.length; i++) {
    const w = list[i];
    if (w === "(" || w === "[") deep++;
    else if (w === ")" || w === "]") { if (deep-- === 0) return false; }
    else if (ENDS_TEMPLATE.has(w)) return false;
    else if (deep === 0 && w[0] === ">") return true;
  }
  return false;
}
const LAST_NAME = /[A-Za-z_]\w*$/;
function chainStart(list, at) {
  let i = at;
  while (i > 1) {
    if (list[i - 1] === ".") i -= 2;
    else break;
    while (i > 0 && list[i] === "]") { let deep = 0; do { if (list[i] === "]") deep++; else if (list[i] === "[") deep--; i--; } while (i > 0 && deep > 0); }
  }
  return i;
}
export function unambiguous(list) {
  let out = null, added = 0;
  for (let i = 1; i < list.length; i++) {
    if (list[i] !== "<" || !isName(list[i - 1])) continue;
    const tail = LAST_NAME.exec(list[i - 1])?.[0];
    if (tail === undefined || TYPED.test(tail) || !readsAsTemplate(list, i)) continue;
    out ??= list.slice();
    const from = chainStart(list, i - 1);
    if (from === i - 1 && tail !== list[from]) {
      out[from + added] = list[from].slice(0, -tail.length) + "(" + tail;
      out.splice(i + added, 0, ")");
      added += 1;
      continue;
    }
    out.splice(from + added, 0, "(");
    out.splice(i + added + 1, 0, ")");
    added += 2;
  }
  return out ?? list;
}

export function joined(given) {
  const list = unambiguous(given);
  const out = [];
  let was = "";
  for (let i = 0; i < list.length; i++) {
    const word = list[i];
    if (word === "") continue;
    if (was !== "" && !TIGHT_AFTER.has(was) && !TIGHT_BEFORE.has(word) && !(was === ">" && word[0] === ">")) out.push(" ");
    out.push(word);
    if (word === ";" || word === "{" || word === "}") out.push("\n");
    was = word;
  }
  return out.join("");
}

export function closes(list, at) {
  const open = list[at], shut = open === "(" ? ")" : open === "[" ? "]" : open === "{" ? "}" : ">";
  let deep = 0;
  for (let i = at; i < list.length; i++) {
    if (list[i] === open) deep++;
    else if (list[i] === shut && --deep === 0) return i;
  }
  return -1;
}

export function parted(list, from, to, by = ",") {
  const out = [];
  let deep = 0, angles = 0, start = from;
  for (let i = from; i < to; i++) {
    const w = list[i];
    if (w === "(" || w === "[" || w === "{") deep++;
    else if (w === ")" || w === "]" || w === "}") deep--;
    else if (w === "<" && opensType(list, i, to)) angles++;
    else if (w === ">" && angles > 0) angles--;
    else if (w === by && deep === 0 && angles === 0) { out.push([start, i]); start = i + 1; }
  }
  if (start < to) out.push([start, to]);
  return out;
}

const TYPED = /^(vec[234]|mat[234]x[234]|array|ptr|atomic|bitcast|texture_\w+|var)$/;
export function opensType(list, at) { return at > 0 && TYPED.test(list[at - 1]); }

const KINDS = new Set(["fn", "struct", "var", "const", "alias", "override", "const_assert"]);

export function parse(text, where) {
  const { words: list, lines } = words(text);
  const items = [], directives = [];
  let i = 0;
  const fail = (at, why) => { throw new Error(where + ":" + (lines[Math.min(at, lines.length - 1)] ?? 1) + ": " + why); };
  while (i < list.length) {
    if (list[i] === ";") { i++; continue; }
    if (list[i] === "enable" || list[i] === "requires" || list[i] === "diagnostic") {
      const end = list.indexOf(";", i); if (end < 0) fail(i, list[i] + " has no end");
      directives.push(joined(list.slice(i, end + 1)).trim()); i = end + 1; continue;
    }
    const start = i, attributes = {};
    while (list[i] === "@") {
      const name = list[i + 1]; i += 2; let args = [];
      if (list[i] === "(") { const end = closes(list, i); if (end < 0) fail(i, "@" + name + " is not closed"); args = parted(list, i + 1, end).map(([a, b]) => joined(list.slice(a, b))); i = end + 1; }
      attributes[name] = args;
    }
    const kind = list[i], head = i;
    if (!KINDS.has(kind)) fail(i, "'" + kind + "' begins no declaration");
    i++;
    if (kind === "var" && list[i] === "<") { while (i < list.length && list[i] !== ">") i++; i++; }
    const name = kind === "const_assert" ? "" : list[i];
    if (kind !== "const_assert" && !isName(name)) fail(i, kind + " has no name");
    let end;
    if (kind === "fn" || kind === "struct") {
      while (i < list.length && list[i] !== "{") i++;
      if (i >= list.length) fail(head, kind + " " + name + " has no body");
      end = closes(list, i); if (end < 0) fail(head, kind + " " + name + " is not closed");
    } else { end = list.indexOf(";", i); if (end < 0) fail(head, kind + " " + name + " has no end"); }
    const own = list.slice(head, end + 1);
    items.push(described({ kind, name, words: own, attributes, line: lines[head], where }));
    i = end + 1; void start;
  }
  return { items, directives };
}

const ASSIGNS = new Set(["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--"]), OPENS_STATEMENT = new Set([";", "{", "}"]);
function isAssigned(w, name, from) {
  for (let j = from; j < w.length; j++) {
    if (w[j] !== name || !OPENS_STATEMENT.has(w[j - 1])) continue;
    let k = j + 1;
    while (w[k] === "." || w[k] === "[") k = w[k] === "." ? k + 2 : closes(w, k) + 1;
    if (ASSIGNS.has(w[k]) || (w[k] === ">" && w[k + 1] === ">=") || (w[k] === "<" && w[k + 1] === "<=")) return true;
  }
  return false;
}
function writableLets(w) {
  for (let i = 0; i < w.length; i++) {
    if (w[i] !== "let" || !isName(w[i + 1])) continue;
    const given = w.indexOf("=", i + 2);
    if (given > 0 && w[given + 1] !== "&" && isAssigned(w, w[i + 1], given)) { w[i] = "var"; console.warn("a shader writes '" + w[i + 1] + "' again after let; it is read as var"); }
  }
}

function described(item) {
  const w = item.words;
  if (item.kind === "fn") {
    writableLets(w);
    const open = 2, shut = closes(w, open), body = w.indexOf("{", shut);
    item.body = body;
    item.params = parted(w, open + 1, shut).map(([a, b]) => {
      const builtin = {}; let i = a;
      while (w[i] === "@") { const name = w[i + 1]; i += 2; let arg = ""; if (w[i] === "(") { const e = closes(w, i); arg = joined(w.slice(i + 1, e)); i = e + 1; } builtin[name] = arg; }
      return { name: w[i], type: joined(w.slice(i + 2, b)).replace(/ /g, ""), builtin: builtin.builtin ?? null };
    });
    let ret = shut + 1;
    if (w[ret] === "->") { ret++; while (w[ret] === "@") { ret += 2; if (w[ret] === "(") ret = closes(w, ret) + 1; } item.returns = joined(w.slice(ret, body)).replace(/ /g, "").trim(); item.returnsAt = [shut + 1, body]; } else item.returns = "";
  } else if (item.kind === "struct") {
    const open = w.indexOf("{");
    item.fields = parted(w, open + 1, w.length - 1).map(([a, b]) => {
      const at = {}; let i = a;
      while (w[i] === "@") { const name = w[i + 1]; i += 2; let arg = ""; if (w[i] === "(") { const e = closes(w, i); arg = joined(w.slice(i + 1, e)); i = e + 1; } at[name] = arg; }
      return { name: w[i], type: joined(w.slice(i + 2, b)).trim(), attributes: at };
    });
  } else if (item.kind === "var") {
    item.space = w[1] === "<" ? joined(w.slice(2, w.indexOf(">"))).replace(/ /g, "") : "";
    const from = w.indexOf(":"); const eq = w.indexOf("=");
    item.type = from < 0 ? "" : joined(w.slice(from + 1, eq < 0 ? w.length - 1 : eq)).trim();
  }
  item.names = references(item);
  item.members = new Set(); for (let i = 1; i < w.length; i++) if (w[i - 1] === "." && isName(w[i])) item.members.add(w[i]);
  return item;
}

export function references(item) {
  const w = item.words, out = [];
  const locals = [new Map()], waiting = [];
  const local = (name) => locals.some((s) => s.has(name));
  let start = 0;
  if (item.kind === "struct") {
    const open = w.indexOf("{"), names = new Set();
    for (const [a, b] of parted(w, open + 1, w.length - 1)) { let i = a; while (w[i] === "@") { i += 2; if (w[i] === "(") i = closes(w, i) + 1; } names.add(i); void b; }
    for (let i = open + 1; i < w.length - 1; i++) if (isName(w[i]) && !names.has(i) && !attributed(w, i)) out.push(i);
    return out;
  }
  const skip = new Set();
  if (item.kind === "fn") {
    skip.add(1);
    const shut = closes(w, 2);
    for (const [a] of parted(w, 3, shut)) { let i = a; while (w[i] === "@") { i += 2; if (w[i] === "(") i = closes(w, i) + 1; } skip.add(i); locals[0].set(w[i], true); }
  } else if (item.kind !== "const_assert") { const at = w.findIndex((x, i) => i > 0 && x === item.name); for (let i = 0; i <= at; i++) skip.add(i); }
  start = 1;
  let round = 0; const loops = [];
  for (let i = start; i < w.length; i++) {
    const x = w[i];
    if (x === "{") { locals.push(new Map()); continue; }
    if (x === "}") { locals.pop(); if (loops.length && loops.at(-1) === locals.length) { loops.pop(); locals.pop(); } continue; }
    if (x === "(") round++;
    if (x === ")") round--;
    if (x === "for" && w[i + 1] === "(") { loops.push(locals.length + 1); locals.push(new Map()); continue; }
    if (x === ";") { for (let k = waiting.length - 1; k >= 0; k--) if (waiting[k][1] >= round) { waiting[k][2].set(waiting[k][0], true); waiting.splice(k, 1); } continue; }
    if (item.kind === "fn" && i > item.body && (x === "let" || x === "var" || x === "const")) {
      let k = i + 1; if (x === "var" && w[k] === "<") { while (w[k] !== ">") k++; k++; }
      skip.add(k); waiting.push([w[k], round, locals.at(-1)]);
      continue;
    }
    if (!isName(x) || skip.has(i) || w[i - 1] === "." || w[i - 1] === "@" || attributed(w, i)) continue;
    if (local(x) || KEY.has(x)) continue;
    out.push(i);
  }
  return out;
}

function attributed(w, i) {
  if (w[i - 1] === "@") return true;
  if (w[i - 1] === "(" && w[i - 3] === "@") return /^(builtin|interpolate|diagnostic)$/.test(w[i - 2]);
  if (w[i - 1] === "," && w[i - 3] === "(" && w[i - 5] === "@") return /^(interpolate|diagnostic)$/.test(w[i - 4]);
  return false;
}

export const KEY = new Set(["_", "fn", "struct", "var", "let", "const", "alias", "override", "if", "else", "for", "while", "loop", "switch", "case", "default", "break", "continue", "continuing", "return", "discard", "true", "false", "const_assert", "read", "write", "read_write", "storage", "uniform", "private", "workgroup", "function"]);

const BUILT = ("bool f32 f16 i32 u32 vec2 vec3 vec4 vec2f vec3f vec4f vec2i vec3i vec4i vec2u vec3u vec4u vec2h vec3h vec4h array atomic ptr sampler sampler_comparison "
  + [2, 3, 4].flatMap((a) => [2, 3, 4].flatMap((b) => ["", "f", "h"].map((t) => "mat" + a + "x" + b + t))).join(" ")
  + " texture_1d texture_2d texture_2d_array texture_3d texture_cube texture_cube_array texture_multisampled_2d texture_depth_2d texture_depth_2d_array texture_depth_cube texture_depth_cube_array texture_depth_multisampled_2d texture_storage_1d texture_storage_2d texture_storage_2d_array texture_storage_3d texture_external binding_array"
  + " rgba8unorm rgba8snorm rgba8uint rgba8sint rgba16unorm rgba16snorm rgba16uint rgba16sint rgba16float rg8unorm rg8snorm rg8uint rg8sint rg16unorm rg16snorm rg16uint rg16sint rg16float r8unorm r8snorm r8uint r8sint r16unorm r16snorm r16uint r16sint r16float r32uint r32sint r32float rg32uint rg32sint rg32float rgba32uint rgba32sint rgba32float bgra8unorm rgb10a2uint rgb10a2unorm rg11b10ufloat"
  + " bitcast all any select arrayLength abs acos acosh asin asinh atan atanh atan2 ceil clamp cos cosh countLeadingZeros countOneBits countTrailingZeros cross degrees determinant distance dot dot4U8Packed dot4I8Packed exp exp2 extractBits faceForward firstLeadingBit firstTrailingBit floor fma fract frexp insertBits inverseSqrt ldexp length log log2 max min mix modf normalize pow quantizeToF16 radians reflect refract reverseBits round saturate sign sin sinh smoothstep sqrt step tan tanh transpose trunc"
  + " dpdx dpdxCoarse dpdxFine dpdy dpdyCoarse dpdyFine fwidth fwidthCoarse fwidthFine textureDimensions textureGather textureGatherCompare textureLoad textureNumLayers textureNumLevels textureNumSamples textureSample textureSampleBias textureSampleCompare textureSampleCompareLevel textureSampleGrad textureSampleLevel textureSampleBaseClampToEdge textureStore"
  + " atomicLoad atomicStore atomicAdd atomicSub atomicMax atomicMin atomicAnd atomicOr atomicXor atomicExchange atomicCompareExchangeWeak pack4x8snorm pack4x8unorm pack4xI8 pack4xU8 pack4xI8Clamp pack4xU8Clamp pack2x16snorm pack2x16unorm pack2x16float unpack4x8snorm unpack4x8unorm unpack4xI8 unpack4xU8 unpack2x16snorm unpack2x16unorm unpack2x16float"
  + " storageBarrier textureBarrier workgroupBarrier workgroupUniformLoad subgroupAdd subgroupExclusiveAdd subgroupInclusiveAdd subgroupAll subgroupAnd subgroupAny subgroupBallot subgroupBroadcast subgroupBroadcastFirst subgroupElect subgroupMax subgroupMin subgroupMul subgroupExclusiveMul subgroupInclusiveMul subgroupOr subgroupShuffle subgroupShuffleDown subgroupShuffleUp subgroupShuffleXor subgroupXor quadBroadcast quadSwapDiagonal quadSwapX quadSwapY").split(" ");
export const BUILTIN = new Set(BUILT);
