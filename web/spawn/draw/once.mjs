const HEAD = /(?:^|\n)[^\n]*?\bfn (\w+)\s*\(/g;
const WORTH = 20000;
const EFFECTS = /\bdiscard\b|\btextureStore\b|\batomic[A-Z]\w*|\b(?:workgroup|storage|texture)Barrier\b|\bworkgroupUniformLoad\b|\bptr\s*</;

function closing(text, at) {
  const open = text[at], shut = open === "{" ? "}" : ")";
  for (let i = at, deep = 0; i < text.length; i++) {
    if (text[i] === open) deep++;
    else if (text[i] === shut && --deep === 0) return i;
  }
  return -1;
}

function functionsOf(text) {
  const out = new Map();
  for (const head of text.matchAll(HEAD)) {
    const paren = head.index + head[0].length - 1, shut = closing(text, paren), open = text.indexOf("{", shut), end = closing(text, open);
    if (shut < 0 || open < 0 || end < 0) continue;
    const params = [...text.slice(paren + 1, shut).matchAll(/(\w+)\s*:/g)].map((found) => found[1]);
    out.set(head[1], { name: head[1], at: head.index, open, end, params, head: text.slice(paren + 1, shut), gives: text.slice(shut + 1, open).replace("->", "").trim(), takesPointer: /\bptr\s*</.test(text.slice(paren, shut)), body: text.slice(open, end + 1), returns: text.slice(shut + 1, open).includes("->") });
  }
  return out;
}

function weigh(functions) {
  const weights = new Map();
  const callsOf = (fn) => [...fn.body.matchAll(/\b(\w+)\s*\(/g)].map((found) => found[1]).filter((name) => functions.has(name));
  const visit = (name) => {
    if (weights.has(name)) return;
    const fn = functions.get(name);
    weights.set(name, fn.body.length);
    let weight = fn.body.length;
    for (const callee of callsOf(fn)) { visit(callee); weight += weights.get(callee); }
    weights.set(name, weight);
  };
  for (const name of functions.keys()) visit(name);
  return weights;
}

const MUTABLE = /\bvar\s*<\s*(?:private|workgroup|storage\s*,\s*(?:read_)?write)\s*>\s*(\w+)/g;
const CALLEES = /\b\w+(?=\s*\()/g;
const BORROWED = /(?<![&\w)\]]\s*)&\s*\(?\s*(\w+)/g;

function unindexed(text) {
  for (let last = ""; last !== text; ) { last = text; text = text.replace(/\[[^[\]]*\]/g, ""); }
  return text;
}

function accesses(wgsl, functions) {
  const names = new Set([...wgsl.matchAll(MUTABLE)].map((found) => found[1])), known = new Map();
  const named_ = names.size === 0 ? null : [...names].join("|");
  const writing = named_ && new RegExp("(?<![.\\w]\\s*)\\b(" + named_ + ")\\b\\s*(?:\\.\\s*\\w+\\s*)*(?:\\+\\+|--|(?:[-+*/%&|^]|<<|>>)?=(?!=))", "g");
  const reading = named_ && new RegExp("\\b(?:" + named_ + ")\\b", "g");
  const of = (text) => {
    const reads = new Set(), writes = new Set(), plain = unindexed(text);
    let acts = EFFECTS.test(text);
    if (named_) {
      for (const found of plain.matchAll(writing)) writes.add(found[1]);
      for (const found of text.matchAll(BORROWED)) if (names.has(found[1])) writes.add(found[1]);
      for (const word of text.match(reading) ?? []) reads.add(word);
    }
    for (const callee of text.match(CALLEES) ?? []) {
      const inner = named(callee);
      if (!inner) continue;
      acts ||= inner.acts;
      for (const one of inner.reads) reads.add(one);
      for (const one of inner.writes) writes.add(one);
    }
    return { reads, writes, acts };
  };
  const named = (name) => {
    if (!functions.has(name)) return null;
    if (!known.has(name)) {
      known.set(name, { reads: new Set(), writes: new Set(), acts: false });
      const fn = functions.get(name), own = of(fn.body);
      own.acts ||= fn.takesPointer;
      known.set(name, own);
    }
    return known.get(name);
  };
  return { of, named };
}

function blockOf(body, at) {
  const open = [];
  for (let i = 0; i < at; i++) if (body[i] === "{") open.push(i); else if (body[i] === "}") open.pop();
  return open.at(-1);
}

function statementStart(body, block, before) {
  let start = block + 1;
  for (let i = block + 1, deep = 0; i < before; i++) {
    const c = body[i];
    if (c === "{" || c === "(") deep++;
    else if (c === "}" || c === ")") {
      deep--;
      if (deep === 0 && c === "}" && !/^\s*else\b/.test(body.slice(i + 1, i + 40))) start = i + 1;
    } else if (c === ";" && deep === 0) start = i + 1;
  }
  return start;
}

function shared(body, fn, callee, kept) {
  const does = kept.named(callee);
  const calls = [];
  for (const found of body.matchAll(new RegExp("\\b" + callee + "\\s*\\(", "g"))) {
    const paren = found.index + found[0].length - 1, shut = closing(body, paren);
    calls.push({ at: found.index, end: shut + 1, args: body.slice(paren + 1, shut).replace(/\s+/g, ""), block: blockOf(body, found.index) });
  }
  if (calls.length < 2 || calls.some((call) => call.args !== calls[0].args || call.block !== calls[0].block)) return null;
  const held = calls[0].args.split(",").filter((arg) => arg !== "");
  if (!held.every((arg) => /^[\d.]+[uif]?$/.test(arg) || fn.params.includes(arg.split(".")[0]))) return null;
  const name = "once_" + callee, at = statementStart(body, calls[0].block, calls[0].at), text = body.slice(calls[0].at, calls[0].end);
  if (/^\s*(?:for|while)\b/.test(body.slice(at))) return null;
  const between = body.slice(at, calls.at(-1).at).replace(new RegExp("\\b" + callee + "\\s*\\(", "g"), "(");
  const { writes, reads, acts } = kept.of(between);
  if (acts || [...writes].some((one) => does.reads.has(one))) return null;
  if (does.writes.size > 0) {
    if ([...does.writes].some((one) => writes.has(one) || reads.has(one))) return null;
    if (/\{|&&|\|\|/.test(body.slice(at, calls[0].at)) || /&&|\|\|/.test(body.slice(calls[0].at, body.indexOf(";", calls[0].end)))) return null;
  }
  let out = body;
  for (const call of calls.reverse()) out = out.slice(0, call.at) + name + out.slice(call.end);
  return out.slice(0, at) + "\n let " + name + " = " + text + ";" + out.slice(at);
}

export function statementsOf(body) {
  const out = [];
  let from = 1;
  for (let i = 1, deep = 0; i < body.length - 1; i++) {
    const c = body[i];
    if (c === "{" || c === "(") deep++;
    else if (c === "}" || c === ")") {
      if (--deep === 0 && c === "}" && !/^\s*else\b/.test(body.slice(i + 1, i + 40))) { out.push(body.slice(from, i + 1)); from = i + 1; }
    } else if (c === ";" && deep === 0) { out.push(body.slice(from, i + 1)); from = i + 1; }
  }
  out.push(body.slice(from, body.length - 1));
  return out.filter((text) => /\S/.test(text));
}

const BRANCHES = /^\s*(?:if|for|while|loop|switch)\b|\{|&&|\|\|/;

export function readingOf(functions, kept) {
  const known = new Map();
  const of = (name, variable) => {
    const key = name + " " + variable;
    if (!known.has(key)) { known.set(key, "stale"); known.set(key, judge(functions.get(name), variable)); }
    return known.get(key);
  };
  const judge = (fn, variable) => {
    if (!kept.named(fn.name).reads.has(variable)) return "clean";
    const word = new RegExp("(?<![.\\w])" + variable + "\\b");
    if (fn.params.includes(variable) || new RegExp("\\b(?:let|var|const)\\s+" + variable + "\\b").test(fn.body)) return "stale";
    const target = new RegExp("(?<![.\\w&])" + variable + "(?=(?:\\s*\\.\\s*\\w+|\\s*\\[[^\\]=;]*\\])*\\s*=(?!=))", "g");
    const whole = new RegExp("^\\s*" + variable + "\\s*=(?!=)");
    for (const text of statementsOf(fn.body)) {
      const calls = [...text.matchAll(/\b(\w+)\s*\(/g)].map((found) => found[1]).filter((callee) => functions.has(callee) && kept.named(callee).reads.has(variable));
      if (word.test(text.replace(target, " "))) return "stale";
      if (calls.some((callee) => of(callee, variable) === "stale")) return "stale";
      if (whole.test(text) && !/&&|\|\|/.test(text)) return "kills";
      if (!BRANCHES.test(text) && calls.some((callee) => of(callee, variable) === "kills")) return "kills";
    }
    return "clean";
  };
  return of;
}

export { functionsOf, weigh, accesses, closing, blockOf, statementStart };

export function privatesOf(wgsl) {
  return new Set([...wgsl.matchAll(/\bvar\s*<\s*private\s*>\s*(\w+)/g)].map((found) => found[1]));
}

export function onceEach(wgsl) {
  const functions = functionsOf(wgsl), weights = weigh(functions), kept = accesses(wgsl, functions), edits = [];
  const privates = privatesOf(wgsl), reading = readingOf(functions, kept);
  for (const fn of functions.values()) {
    let body = fn.body;
    const callees = new Set([...body.matchAll(/\b(\w+)\s*\(/g)].map((found) => found[1]));
    for (const callee of callees) {
      const it = functions.get(callee);
      if (!it || !it.returns || weights.get(callee) < WORTH) continue;
      const does = kept.named(callee);
      if (does.acts || [...does.writes].some((one) => !privates.has(one) || reading(callee, one) === "stale")) continue;
      body = shared(body, fn, callee, kept) ?? body;
    }
    if (body !== fn.body) edits.push({ fn, body });
  }
  let out = wgsl;
  for (const { fn, body } of edits.sort((a, b) => b.fn.open - a.fn.open)) out = out.slice(0, fn.open) + body + out.slice(fn.end + 1);
  return out;
}
