const TOKEN = /\s+|[A-Za-z_]\w*|0[xX][0-9a-fA-F]+[iu]?|(?:\d+\.\d*|\.\d+|\d+)(?:[eE][+-]?\d+)?[iufh]?|->|<<=|>>=|&&|\|\||[-+*/%&|^]=|==|!=|<=|>=|<<|>>|\+\+|--|[^\s]/y;
const NAME = /^[A-Za-z_]/, NUMBER = /^\.?\d/, FLOATS = new Set(["f32", "f16", "af"]), INTS = new Set(["i32", "u32", "ai"]), SHORT = { f: "f32", i: "i32", u: "u32", h: "f16" };
const vec = (n, of) => (n === 1 ? of : { vec: n, of }), sizeOf = (t) => (typeof t === "string" ? (FLOATS.has(t) || INTS.has(t) || t === "bool" ? 1 : 0) : t?.vec ?? 0), elemOf = (t) => (typeof t === "string" ? t : t?.vec ? t.of : null);
const wordOf = (t) => (typeof t === "string" ? { af: "f32", ai: "i32" }[t] ?? t : "vec" + t.vec + "<" + wordOf(t.of) + ">"), isSame = (a, b) => sizeOf(a) === sizeOf(b) && elemOf(a) === elemOf(b);
const LEVELS = [["||"], ["&&"], ["|"], ["^"], ["&"], ["==", "!=", "<", ">", "<=", ">="], ["<<", ">>"], ["+", "-"], ["*", "/", "%"]];
const isBits = (op) => op === "&" || op === "|" || op === "^", isMixed = (op, under) => under !== undefined && ((op === "||" && under === "&&") || (isBits(op) && under !== op) || ((op === "<<" || op === ">>" || /^([=!]=|[<>]=?)$/.test(op)) && (isBits(under) || under === "<<" || under === ">>" || (op === "<<" || op === ">>"))));
const ALIKE = new Set("abs acos acosh asin asinh atan atanh atan2 ceil clamp cos cosh degrees exp exp2 floor fma fract inverseSqrt log log2 max min mix pow radians round saturate sign sin sinh smoothstep sqrt step tan tanh trunc quantizeToF16".split(" "));
const FLOATED = new Set("acos acosh asin asinh atan atanh atan2 ceil cos cosh degrees exp exp2 floor fma fract inverseSqrt log log2 mix pow radians round saturate sin sinh smoothstep sqrt step tan tanh trunc".split(" "));
const FIRST = new Set("normalize reflect refract faceForward dpdx dpdy dpdxFine dpdyFine dpdxCoarse dpdyCoarse fwidth fwidthFine fwidthCoarse countOneBits countLeadingZeros countTrailingZeros firstLeadingBit firstTrailingBit reverseBits extractBits insertBits cross workgroupUniformLoad subgroupBroadcastFirst".split(" "));
const FIXED = { any: "bool", all: "bool", arrayLength: "u32", textureNumLayers: "u32", textureNumLevels: "u32", pack4x8unorm: "u32", pack4x8snorm: "u32", pack2x16unorm: "u32", pack2x16snorm: "u32", pack2x16float: "u32", unpack4x8unorm: vec(4, "f32"), unpack4x8snorm: vec(4, "f32"), unpack2x16unorm: vec(2, "f32"), unpack2x16snorm: vec(2, "f32"), unpack2x16float: vec(2, "f32") };

export function mend(text) {
  const words = [], spots = []; TOKEN.lastIndex = 0;
  for (let at = 0; at < text.length; ) { TOKEN.lastIndex = at; const m = TOKEN.exec(text); if (!m) return text; if (!/^\s/.test(m[0])) { words.push(m[0]); spots.push(at); } at = TOKEN.lastIndex; }
  const ends = words.map((w, i) => spots[i] + w.length), before = new Map(), after = new Map(), structs = new Map(), aliases = new Map(), globals = new Map(), fns = new Map(), bodies = [];
  let k = 0, scopes = [], back = null;
  const wrap = (node, word) => { before.set(node.from, word + "(" + (before.get(node.from) ?? "")); after.set(node.to, (after.get(node.to) ?? "") + ")"); };
  const fail = () => { throw new Error("mend: " + words.slice(Math.max(0, k - 6), k + 6).join(" ")); }, take = (w) => { if (words[k] !== w) fail(); k++; };

  function type() {
    const name = words[k++]; let args = null;
    if (words[k] === "<") { k++; args = []; while (words[k] !== ">") { if (NAME.test(words[k])) args.push(type()); else { args.push(words[k]); k++; } if (words[k] === ",") k++; if (words[k] === ">>") { words[k] = ">"; words.splice(k, 0, ">"); spots.splice(k + 1, 0, spots[k] + 1); ends.splice(k, 0, spots[k] + 1); } } k++; }
    return typed(name, args);
  }
  function typed(name, args) {
    const v = /^vec([234])([fiuh])?$/.exec(name); if (v) return vec(+v[1], v[2] ? SHORT[v[2]] : args ? elemOf(args[0]) : null);
    const m = /^mat([234])x([234])([fh])?$/.exec(name); if (m) return { mat: +m[1], rows: +m[2] };
    if (name === "array" || name === "binding_array") return { array: args?.[0] ?? null }; if (name === "atomic") return { atomic: args[0] }; if (name === "ptr") return { ptr: args[1] };
    if (/^texture/.test(name)) return { texture: name, of: args?.[0] }; return aliases.get(name) ?? name;
  }
  const isType = (name) => /^(vec[234][fiuh]?|mat[234]x[234][fh]?|array|f32|i32|u32|f16|bool)$/.test(name) || structs.has(name) || aliases.has(name);

  function fit(node, want) {
    if (!node.type || !want) return; const n = sizeOf(want), m = sizeOf(node.type), a = elemOf(want), b = elemOf(node.type); if (n === 0 || m === 0 || a === null || b === null || isSame(node.type, want) || a === "bool" || b === "bool") return;
    if (m === n && (b === "ai" || (b === "af" && FLOATS.has(a)))) return; if (m !== n && m !== 1) return; wrap(node, wordOf(want)); node.type = want;
  }
  const blend = (types) => { let of = null; for (const t of types) { const e = elemOf(t); if (e === null || e === "bool") return null; if (of === null || of === "ai" || (of === "af" && FLOATS.has(e)) || (INTS.has(of) && FLOATS.has(e))) of = of === "af" && e === "ai" ? of : INTS.has(of) && of !== "ai" && e === "af" ? "f32" : e; else if (FLOATS.has(of) && INTS.has(e) && e !== "ai" && of === "af") of = "f32"; } return of; };
  function unite(nodes, isWide) {
    if (nodes.some((n) => !n.type)) return null; const of = blend(nodes.map((n) => n.type)); if (of === null) return null; const wide = Math.max(...nodes.map((n) => sizeOf(n.type)));
    for (const n of nodes) { const size = sizeOf(n.type), e = elemOf(n.type), isLoose = e === of || e === "ai" || (e === "af" && FLOATS.has(of)); if (isLoose && (size === wide || !isWide)) continue; if (size !== wide && size !== 1) return null; fit(n, vec(isWide ? wide : size, of)); }
    return vec(wide, of);
  }
  function expression(level = 0) {
    if (level === LEVELS.length) return unary(); let left = expression(level + 1);
    while (LEVELS[level].includes(words[k])) { const op = words[k++], right = expression(level + 1), node = { from: left.from, to: right.to, type: null, op }; for (const one of [left, right]) if (isMixed(op, one.op)) wrap(one, ""); node.type = joined(op, left, right); left = node; }
    return left;
  }
  function joined(op, a, b) {
    if (op === "&&" || op === "||") return "bool"; if (!a.type || !b.type) return null;
    if (a.type.mat || b.type.mat) { if (op !== "*") return a.type; if (a.type.mat && b.type.mat) return { mat: b.type.mat, rows: a.type.rows }; if (a.type.mat) return b.type.vec ? vec(a.type.rows, "f32") : a.type; return a.type.vec ? vec(b.type.mat, "f32") : b.type; }
    if (elemOf(a.type) === "bool") return a.type;
    if (op === "<<" || op === ">>") { if (sizeOf(a.type) && elemOf(b.type) !== "ai" && elemOf(b.type) !== "u32") fit(b, vec(sizeOf(b.type), "u32")); if (sizeOf(a.type) > 1 && sizeOf(b.type) === 1) fit(b, vec(sizeOf(a.type), "u32")); return a.type; }
    const compares = /^([=!]=|[<>]=?)$/.test(op), bits = op === "&" || op === "|" || op === "^", got = unite([a, b], compares || bits); return compares ? vec(Math.max(sizeOf(a.type), sizeOf(b.type)) || 1, "bool") : got;
  }
  function unary() {
    const from = k, w = words[k];
    if (w === "-" || w === "!" || w === "~") { k++; const one = unary(); return { from, to: one.to, type: one.type }; } if (w === "&") { k++; const one = unary(); return { from, to: one.to, type: { ptr: one.type } }; } if (w === "*") { k++; const one = unary(); return { from, to: one.to, type: one.type?.ptr ?? null }; }
    return postfix();
  }
  function postfix() {
    const from = k; let t = primary(from);
    for (;;) {
      if (words[k] === ".") { const name = words[k + 1]; k += 2; const at = t?.ptr ?? t; t = at?.vec ? vec(name.length, at.of) : typeof at === "string" ? structs.get(at)?.get(name) ?? null : null; }
      else if (words[k] === "[") { k++; const i = expression(); take("]"); if (FLOATS.has(i.type)) wrap(i, "u32"); const at = t?.ptr ?? t; t = at?.array ?? (at?.vec ? at.of : at?.mat ? vec(at.rows, "f32") : null); }
      else return { from, to: k - 1, type: t };
    }
  }
  function given() { take("("); const list = []; while (words[k] !== ")") { list.push(expression()); if (words[k] === ",") k++; } k++; return list; }
  function primary() {
    const w = words[k];
    if (w === "(") { k++; const one = expression(); take(")"); return one.type; }
    if (NUMBER.test(w)) { k++; return /^0x/i.test(w) ? (/u$/.test(w) ? "u32" : /i$/.test(w) ? "i32" : "ai") : /u$/.test(w) ? "u32" : /i$/.test(w) ? "i32" : /f$/.test(w) ? "f32" : /h$/.test(w) ? "f16" : /[.eE]/.test(w) ? "af" : "ai"; }
    if (w === "true" || w === "false") { k++; return "bool"; } if (!NAME.test(w)) fail();
    for (let i = scopes.length - 1; i >= 0; i--) if (scopes[i].has(w)) { k++; return scopes[i].get(w); }
    if (w === "bitcast") { k++; take("<"); const t = type(); take(">"); given(); return t; }
    if (isType(w) && !globals.has(w)) return made();
    if (words[k + 1] === "(") { k++; return called(w, given()); }
    k++; return globals.get(w) ?? null;
  }
  function made() {
    const name = words[k], t = type(), args = given();
    if (t.vec) { const of = t.of ?? blend(args.map((a) => a.type).filter(Boolean)); if (t.of && args.length > 1) for (const a of args) if (a.type) fit(a, vec(sizeOf(a.type) || 1, t.of)); return vec(t.vec, of); }
    if (t.array && args.length) for (const a of args) fit(a, t.array); else if (typeof t === "string" && structs.has(name)) [...structs.get(name).values()].forEach((f, i) => { if (args[i]) fit(args[i], f); }); return t;
  }
  function called(name, args) {
    const fn = fns.get(name); if (fn) { fn.params.forEach((p, i) => { if (args[i]) fit(args[i], p); }); return fn.returns; }
    if (name in FIXED) return FIXED[name]; const one = args[0]?.type ?? null;
    if (ALIKE.has(name)) { if (args.some((a) => !a.type)) return args.map((a) => a.type).find((t) => t && sizeOf(t) > 1) ?? null; if (FLOATED.has(name)) for (const a of args) if (INTS.has(elemOf(a.type)) && elemOf(a.type) !== "ai") fit(a, vec(sizeOf(a.type), "f32")); if (name === "mix" && sizeOf(args[2]?.type) === 1) { const of = unite(args.slice(0, 2), true); return of; } return args.length === 1 ? one : unite(args, true); }
    if (name === "select") { const got = unite(args.slice(0, 2), true); if (got && sizeOf(got) === 1 && sizeOf(args[2]?.type) > 1) { const wide = vec(sizeOf(args[2].type), elemOf(got)); fit(args[0], wide); fit(args[1], wide); return wide; } return got ?? one; }
    if (name === "dot") { unite(args, true); return elemOf(one); } if (name === "length" || name === "distance" || name === "determinant") return "f32"; if (FIRST.has(name)) return one; if (name === "transpose") return one?.mat ? { mat: one.rows, rows: one.mat } : null;
    if (/^atomic(Load|Add|Sub|Max|Min|And|Or|Xor|Exchange)$/.test(name)) { const t = one?.ptr?.atomic ?? null; if (args[1]) fit(args[1], t); return t; } if (name === "atomicStore") { if (args[1]) fit(args[1], one?.ptr?.atomic); return null; }
    if (name === "textureDimensions") return vec(/3d/.test(one?.texture) ? 3 : 2, "u32"); if (/^textureGather/.test(name)) return vec(4, "f32"); if (/^texture(Sample|Load)/.test(name)) return /Compare/.test(name) || /depth/.test(one?.texture) ? "f32" : one?.texture ? vec(4, /storage/.test(one.texture) ? "f32" : elemOf(one.of) ?? "f32") : null; return null;
  }

  const declare = (name, t) => scopes.at(-1).set(name, t), settled = (t) => (t === "ai" ? "i32" : t === "af" ? "f32" : t?.vec ? vec(t.vec, settled(t.of)) : t);
  function declares() {
    const isConst = words[k++] === "const"; if (words[k] === "<") while (words[k++] !== ">"); const name = words[k++]; let t = null; if (words[k] === ":") { k++; t = type(); }
    if (words[k] === "=") { k++; const v = expression(); if (t) fit(v, t); else t = isConst ? v.type : settled(v.type); } return [name, t];
  }
  function simple() {
    if (words[k] === "let" || words[k] === "var" || words[k] === "const") { declare(...declares()); return; }
    if (words[k] === "_" && words[k + 1] === "=") { k += 2; expression(); return; }
    const to = unary(), op = words[k]; if (op === "++" || op === "--") { k++; return; } if (op === "=" || /^(<<|>>|[-+*/%&|^])=$/.test(op)) { k++; const v = expression(); if (op === "=") fit(v, to.type); else if (/^(<<|>>)/.test(op)) joined(op.slice(0, 2), to, v); else if (v.type && to.type && sizeOf(to.type)) fit(v, sizeOf(v.type) === 1 && !/[&|^]/.test(op) ? elemOf(to.type) : to.type); }
  }
  function block() { take("{"); scopes.push(new Map()); while (words[k] !== "}") statement(); k++; scopes.pop(); }
  function statement() {
    const w = words[k];
    if (w === ";") k++; else if (w === "{") block(); else if (w === "if") { k++; expression(); block(); if (words[k] === "else") { k++; if (words[k] === "if") statement(); else block(); } }
    else if (w === "for") { k++; take("("); scopes.push(new Map()); if (words[k] !== ";") simple(); take(";"); if (words[k] !== ";") expression(); take(";"); if (words[k] !== ")") simple(); take(")"); block(); scopes.pop(); }
    else if (w === "while") { k++; expression(); block(); } else if (w === "loop" || w === "continuing") { k++; block(); }
    else if (w === "switch") { k++; const of = expression(); take("{"); while (words[k] !== "}") { if (words[k] === "default") k++; else { take("case"); while (words[k] !== ":" && words[k] !== "{") { if (words[k] === "default") k++; else fit(expression(), of.type); if (words[k] === ",") k++; } } if (words[k] === ":") k++; block(); } k++; }
    else if (w === "return") { k++; if (words[k] !== ";") fit(expression(), back); take(";"); } else if (w === "break" && words[k + 1] === "if") { k += 2; expression(); take(";"); } else if (w === "break" || w === "continue" || w === "discard") { k++; take(";"); } else { simple(); take(";"); }
  }
  const attributes = () => { while (words[k] === "@") { k += 2; if (words[k] === "(") { let deep = 0; do { if (words[k] === "(") deep++; else if (words[k] === ")") deep--; k++; } while (deep > 0); } } }, skip = () => { while (words[k] !== ";") k++; k++; };

  try {
    for (k = 0; k < words.length; k++) if (words[k] === "struct") structs.set(words[k + 1], new Map());
    const later = []; k = 0;
    while (k < words.length) {
      attributes(); const w = words[k];
      if (w === ";") k++; else if (w === "enable" || w === "diagnostic" || w === "requires" || w === "const_assert") skip(); else if (w === "alias") { k++; const name = words[k++]; take("="); aliases.set(name, type()); take(";"); }
      else if (w === "struct") { const fields = structs.get(words[k + 1]); k += 2; take("{"); while (words[k] !== "}") { attributes(); const name = words[k++]; take(":"); fields.set(name, type()); if (words[k] === ",") k++; } k++; }
      else if (w === "var" || w === "const" || w === "override") { const from = k; k++; if (words[k] === "<") while (words[k++] !== ">"); const name = words[k++]; if (words[k] === ":") { k++; globals.set(name, type()); } later.push(from); skip(); }
      else if (w === "fn") { k++; const name = words[k++], params = [], names = []; take("("); while (words[k] !== ")") { attributes(); names.push(words[k++]); take(":"); params.push(type()); if (words[k] === ",") k++; } k++; let returns = null; if (words[k] === "->") { k++; attributes(); returns = type(); } fns.set(name, { params, returns }); bodies.push([k, names, params, returns]); let deep = 0; do { if (words[k] === "{") deep++; else if (words[k] === "}") deep--; k++; } while (deep > 0); }
      else fail();
    }
    scopes = [new Map()]; for (const from of later) { k = from; const [name, t] = declares(); if (!globals.has(name)) globals.set(name, t); }
    for (const [at, names, params, returns] of bodies) { k = at; scopes = [new Map(names.map((n, i) => [n, params[i]]))]; back = returns; block(); }
  } catch (error) { if (/^mend: /.test(error.message)) return text; throw error; }
  if (before.size === 0) return text;
  let out = "", from = 0; for (let i = 0; i < words.length; i++) { out += text.slice(from, spots[i]) + (before.get(i) ?? "") + words[i] + (after.get(i) ?? ""); from = ends[i]; } return out + text.slice(from);
}
