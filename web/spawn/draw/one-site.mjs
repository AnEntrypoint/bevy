import { accesses, blockOf, closing, functionsOf, privatesOf, readingOf, statementStart, weigh } from "./once.mjs";

const WORTH = 20000, MOST = 16;
const ENTRY = /@(?:vertex|fragment|compute)\b[^;{}]*$/;
const ACTS = /\btextureStore\b|\batomic[A-Z]\w*|\b(?:workgroup|storage|texture)Barrier\b|\bworkgroupUniformLoad\b/;
const SLOPES = /\btextureSample(?:Bias|Compare)?\s*\(|\bdpd[xy]\w*\s*\(|\bfwidth\w*\s*\(/;
const UNSTORED = /\b(?:texture_\w+|sampler\w*|ptr|atomic)\b/;
const CALL = /\b(\w+)\s*\(/g;

const graphs = new WeakMap();

function graphOf(functions) {
  let graph = graphs.get(functions);
  if (graph !== undefined) return graph;
  const calls = new Map(), callers = new Map();
  for (const [name, fn] of functions) calls.set(name, [...fn.body.matchAll(CALL)].map((found) => found[1]).filter((callee) => functions.has(callee)));
  for (const [name, list] of calls) for (const callee of new Set(list)) { if (!callers.has(callee)) callers.set(callee, []); callers.get(callee).push(name); }
  graphs.set(functions, (graph = { calls, callers }));
  return graph;
}

const callsOf = (functions, name) => graphOf(functions).calls.get(name);

function above(functions, callee) {
  const { callers } = graphOf(functions), seen = new Set(), next = [callee];
  while (next.length > 0) for (const name of callers.get(next.pop()) ?? []) if (!seen.has(name)) { seen.add(name); next.push(name); }
  seen.delete(callee);
  return [...functions.keys()].filter((name) => seen.has(name));
}

function treeOf(functions, name, without, seen = new Set()) {
  if (seen.has(name)) return seen;
  seen.add(name);
  for (const callee of callsOf(functions, name)) if (callee !== without) treeOf(functions, callee, without, seen);
  return seen;
}

function partsOf(list) {
  const out = [];
  let from = 0;
  for (let i = 0, deep = 0; i <= list.length; i++) {
    const c = list[i];
    if (c === "(" || c === "[" || (c === "<" && /\b(?:array|vec\d\w?|mat\dx\d\w?|bitcast)\s*$/.test(list.slice(0, i)))) deep++;
    else if (c === ")" || c === "]" || (c === ">" && deep > 0 && /<[^()]*$/.test(list.slice(0, i)))) deep--;
    else if (i === list.length || (c === "," && deep === 0)) { out.push(list.slice(from, i).trim()); from = i + 1; }
  }
  return out.filter((part) => part !== "");
}

function rootOf(functions, callee) {
  const reaching = above(functions, callee);
  let best = null;
  for (const root of reaching) {
    if (ENTRY.test(functions.get(root).before)) continue;
    const under = treeOf(functions, root, callee), chain = new Set(reaching.filter((name) => under.has(name)));
    if (![...functions.keys()].every((from) => chain.has(from) || callsOf(functions, from).every((to) => to === root || !chain.has(to)))) continue;
    const most = paths(functions, root, callee, chain);
    if (most < 2 || most > MOST) continue;
    if (!best || most > best.most || (most === best.most && under.size < best.under.size)) best = { root, under, chain, most };
  }
  return best;
}

function paths(functions, name, callee, chain, known = new Map()) {
  if (!known.has(name)) known.set(name, callsOf(functions, name).reduce((sum, to) => sum + (to === callee ? 1 : chain.has(to) ? paths(functions, to, callee, chain, known) : 0), 0));
  return known.get(name);
}

function loopsOf(body) {
  return [...body.matchAll(/\b(?:for|while|loop|continuing)\b/g)].map((found) => {
    let at = found.index + found[0].length;
    while (/\s/.test(body[at])) at++;
    if (body[at] === "(") at = closing(body, at) + 1;
    const open = body.indexOf("{", at);
    return [found.index, closing(body, open)];
  });
}

function statementEnd(body, from) {
  for (let i = from, deep = 0; i < body.length; i++) {
    if (body[i] === "(" || body[i] === "[") deep++;
    else if (body[i] === ")" || body[i] === "]") deep--;
    else if (deep <= 0 && (body[i] === ";" || body[i] === "{")) return i;
  }
  return body.length;
}

function suspended(fn, targets, callee, made, kept, writesOf) {
  let body = fn.body;
  const find = new RegExp("\\b(" + [...targets].join("|") + ")\\s*\\(", "g");
  for (;;) {
    const sites = [...body.matchAll(find)].map((found) => ({ name: found[1], at: found.index, paren: found.index + found[0].length - 1 })).map((site) => ({ ...site, shut: closing(body, site.paren) }));
    if (sites.length === 0) return body.replaceAll("\u0001", "");
    const site = sites.reduce((first, next) => (next.shut < first.shut ? next : first));
    if (loopsOf(body).some(([from, to]) => site.at > from && site.at < to)) return null;
    const start = statementStart(body, blockOf(body, site.at), site.at);
    const head = body.slice(start, site.at), whole = body.slice(start, statementEnd(body, site.shut + 1));
    if (/\{/.test(head) || /&&|\|\|/.test(whole) || /^\s*(?:for|while|loop)\b/.test(head)) return null;
    const rest = kept.of(head + body.slice(site.shut + 1, start + whole.length));
    if ([...rest.writes].some((one) => writesOf.reads.has(one) || writesOf.writes.has(one))) return null;
    const args = partsOf(body.slice(site.paren + 1, site.shut)), name = "join_" + made.count++ + "_";
    const leave = "return " + fn.gives + "();";
    let before;
    if (site.name === callee) {
      if (args.length !== made.types.length) return null;
      before = "\n if (join_seen_ >= join_have_) { " + args.map((arg, i) => "join_in" + i + "_ = " + arg + "; ").join("") + "join_want_ = true; " + leave + " }\n let " + name + " = join_got_[join_seen_]; join_seen_ += 1u;";
    } else before = "\n let " + name + " = " + site.name + "\u0001(" + args.join(", ") + "); if (join_want_) { " + leave + " }";
    body = body.slice(0, start) + before + body.slice(start, site.at) + name + body.slice(site.shut + 1);
  }
}

function join(wgsl, functions, kept, callee) {
  const it = functions.get(callee), does = kept.named(callee);
  const typed = partsOf(it.head).map((part) => part.slice(part.indexOf(":") + 1).trim());
  if (!it.gives || UNSTORED.test(it.head) || UNSTORED.test(it.gives) || it.gives.startsWith("@")) return null;
  const found = rootOf(functions, callee);
  if (!found) return null;
  const { root, under, chain, most } = found;
  if ([...treeOf(functions, callee)].some((name) => SLOPES.test(functions.get(name).body))) return null;
  if ([...under].some((name) => SLOPES.test(functions.get(name).body) || ACTS.test(functions.get(name).body))) return null;
  if ([...chain].some((name) => !functions.get(name).gives)) return null;
  const emptied = wgsl.slice(0, it.open) + "{ }" + wgsl.slice(it.end + 1), left = functionsOf(emptied), without = accesses(emptied, left);
  const rest = without.named(root), privates = privatesOf(wgsl), reading = readingOf(left, without);
  if ([...rest.reads].some((one) => does.writes.has(one))) return null;
  for (const one of rest.writes) {
    if (!privates.has(one) || does.writes.has(one) || reading(root, one) === "stale") return null;
    if ([...under].some((name) => new RegExp("&\\s*\\(?\\s*" + one + "\\b").test(functions.get(name).body))) return null;
  }
  const made = { count: 0, types: typed }, edits = [];
  for (const name of chain) {
    const fn = functions.get(name), targets = new Set([callee, ...chain].filter((to) => callsOf(functions, name).includes(to)));
    const body = suspended(fn, targets, callee, made, without, does);
    if (body === null) return null;
    edits.push({ fn, body });
  }
  let out = wgsl;
  for (const { fn, body } of edits.sort((a, b) => b.fn.open - a.fn.open)) {
    if (fn.name !== root) { out = out.slice(0, fn.open) + body + out.slice(fn.end + 1); continue; }
    const signature = "(" + fn.head + ") -> " + fn.gives + " ";
    const again = "{\n join_have_ = 0u;\n loop {\n join_seen_ = 0u; join_want_ = false;\n let join_out_ = join_body_(" + fn.params.join(", ") + ");\n if (!join_want_) { return join_out_; }\n join_got_[join_have_] = " + callee + "(" + typed.map((_, i) => "join_in" + i + "_").join(", ") + "); join_have_ += 1u;\n }\n }";
    out = out.slice(0, fn.open) + again + "\nfn join_body_" + signature + body + out.slice(fn.end + 1);
  }
  const held = ["join_have_: u32", "join_seen_: u32", "join_want_: bool", "join_got_: array<" + it.gives + ", " + most + ">", ...typed.map((type, i) => "join_in" + i + "_: " + type)];
  return out + "\n" + held.map((one) => "var<private> " + one + ";").join("\n") + "\n";
}

export function asOneSite(wgsl) {
  if (/\bjoin_/.test(wgsl)) return wgsl;
  const functions = functionsOf(wgsl), weights = weigh(functions), kept = accesses(wgsl, functions);
  for (const fn of functions.values()) fn.before = wgsl.slice(Math.max(0, fn.at - 200), wgsl.indexOf("fn " + fn.name, fn.at));
  const sites = new Map();
  for (const name of functions.keys()) for (const callee of callsOf(functions, name)) sites.set(callee, (sites.get(callee) ?? 0) + 1);
  const called = [...sites.keys()].filter((name) => weights.get(name) >= WORTH).sort((a, b) => weights.get(b) - weights.get(a));
  for (const callee of called) {
    const out = join(wgsl, functions, kept, callee);
    if (out !== null) return out;
  }
  return wgsl;
}
