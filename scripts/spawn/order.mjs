import { isFunction, walk } from "./ast.mjs";

const AT_ONCE = new Set(["map", "forEach", "filter", "reduce", "reduceRight", "flatMap", "some", "every", "find", "findIndex", "findLast", "sort", "toSorted", "from", "fromEntries"]);

export function usesAtStart(world, path) {
  const { ast } = world.module(path), uses = [], entered = new Set();
  const note = (node, called) => {
    const to = node.binding?.kind === "import" ? world.binding(path, node.binding) : null;
    if (to?.binding && to.path !== path && (called || to.binding.kind !== "function")) uses.push({ to: to.path, name: node.name, line: node.loc.start.line });
  };
  const enter = (fn) => { if (entered.has(fn)) return; entered.add(fn); for (const p of fn.params) look(p); look(fn.body); };
  const look = (top) => walk(top, (n) => {
    if (n.type === "ImportDeclaration" || n.type === "ExportAllDeclaration" || n.type === "ExportNamedDeclaration" && !n.declaration) return false;
    if (isFunction(n)) return false;
    if (n.type === "CallExpression" || n.type === "NewExpression") {
      const { callee } = n, own = callee.type === "Identifier" ? callee.binding : null, made = own?.kind === "function" ? own.node : own?.node?.init;
      if (made && isFunction(made)) enter(made);
      if (callee.type === "Identifier") note(callee, true);
      if (isFunction(callee)) enter(callee);
      if (callee.type === "MemberExpression" && AT_ONCE.has(callee.property.name)) for (const a of n.arguments) if (isFunction(a)) enter(a);
    } else if (n.type === "Identifier") note(n, false);
  });
  look(ast);
  return uses;
}

export function startOrder(world, order) {
  const brought = new Map(), used = new Map();
  const imports = (path) => {
    if (!brought.has(path)) brought.set(path, world.module(path).ast.body.filter((s) => s.source).map((s) => world.resolve(s.source.value, path)).filter((to) => to && /\.m?js$/.test(to)));
    return brought.get(path);
  };
  const run = (list) => {
    const at = new Map(), seen = new Map();
    const visit = (first, entry) => {
      const stack = [[first, 0]]; seen.set(first, entry);
      while (stack.length) {
        const top = stack.at(-1), next = imports(top[0])[top[1]++];
        if (next === undefined) { at.set(top[0], at.size); stack.pop(); } else if (!seen.has(next)) { seen.set(next, entry); stack.push([next, 0]); }
      }
    };
    for (const path of list) if (!seen.has(path)) visit(path, path);
    const early = [];
    for (const [path, mine] of at) {
      if (!used.has(path)) used.set(path, usesAtStart(world, path));
      const bad = used.get(path).find((u) => at.get(u.to) > mine);
      if (bad) early.push({ path, ...bad, entry: seen.get(path) });
    }
    return early;
  };
  let list = [...order], early = run(list);
  const stuck = new Set();
  for (let one; (one = early.find((e) => !stuck.has(e.path))); ) {
    const without = list.filter((p) => p !== one.path), at = without.indexOf(one.entry), next = at < 0 ? [one.path, ...without] : without.toSpliced(at, 0, one.path), then = run(next);
    if (then.length < early.length) { list = next; early = then; } else stuck.add(one.path);
  }
  return { order: list, early };
}
