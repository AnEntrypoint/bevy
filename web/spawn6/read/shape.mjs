const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v) && !ArrayBuffer.isView(v);
const copy = (v) => (Array.isArray(v) ? v.map(copy) : isMap(v) ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, copy(x)])) : v);

export const scriptPath = (ref) => String(ref).replace(/^(?:\.?\/)+/, "");

export function cdnName(text) {
  if (typeof text !== "string") return null;
  const m = /^(?:https?:\/\/[^/]+)?(?:\.?\/)?(cdn\/.+)$/.exec(text);
  return m ? m[1] : null;
}

export function templateRef(ref) {
  const [path, name = ""] = String(ref).split("#");
  return { path: scriptPath(path), name };
}

export function merge(under, over) {
  if (over === undefined) return copy(under);
  if (!isMap(under) || !isMap(over) || (over.kind !== undefined && under.kind !== undefined && over.kind !== under.kind)) return copy(over);
  const out = {};
  for (const key of Object.keys(under)) out[key] = Object.hasOwn(over, key) ? merge(under[key], over[key]) : copy(under[key]);
  for (const key of Object.keys(over)) if (!Object.hasOwn(under, key)) out[key] = copy(over[key]);
  return out;
}

export function templateIn(module, { path, name }) {
  if (name) { if (module?.[name] === undefined) throw new Error(`${path}: no export ${name}`); return module[name]; }
  if (module?.default !== undefined) return module.default;
  const all = Object.keys(module ?? {});
  if (all.length !== 1) throw new Error(`${path}: say which of its exports with #`);
  return module[all[0]];
}

export function dressed(spec, moduleOf, seen = []) {
  if (spec.template === undefined || spec.template === null) return spec;
  const ref = templateRef(spec.template), key = `${ref.path}#${ref.name}`;
  if (seen.includes(key)) throw new Error(`${key}: the template names itself`);
  const module = moduleOf(ref.path);
  if (!module) throw new Error(`${ref.path}: no such template`);
  const base = dressed(templateIn(module, ref), moduleOf, [...seen, key]), { template, overrides, ...own } = spec;
  return merge(merge(base, overrides ?? {}), own);
}

export function expand(spec, moduleOf, parent = null, index = 0, out = []) {
  const { children, ...row } = dressed(spec, moduleOf);
  const said = row.id ?? (parent === null ? undefined : String(index));
  if (parent !== null) { row.id = said.startsWith(`${parent}/`) ? said : `${parent}/${said}`; row.parent = parent; }
  out.push(row);
  if (children?.length) {
    if (row.id === undefined) throw new Error("a thing with children needs an id before it is expanded");
    children.forEach((child, i) => expand(child, moduleOf, row.id, i, out));
  }
  return out;
}

export function templatesIn(spec, out = []) {
  if (!isMap(spec)) return out;
  if (typeof spec.template === "string") { const { path } = templateRef(spec.template); if (!out.includes(path)) out.push(path); }
  for (const child of spec.children ?? []) templatesIn(child, out);
  for (const one of spec.scatter?.templates ?? []) templatesIn(one, out);
  return out;
}
