import { patternIds } from "./ast.mjs";

const ELEMENTS = { Uint32Array: "u32", Uint8Array: "u32", Uint16Array: "u32", Int32Array: "i32", Int16Array: "i32", Int8Array: "i32", Float32Array: "f32" };

export function buffersOf(world, evaluator) {
  const known = new Map();
  const names = (path) => {
    let n = known.get(path);
    if (n) return n;
    known.set(path, (n = new Set()));
    const e = world.module(path).exports.names.get("buffers"), init = e?.declarator?.init;
    if (init?.type === "ObjectExpression") for (const p of init.properties) if (p.type === "Property" && !p.computed) n.add(p.key.name ?? p.key.value);
    return n;
  };
  return (node, frame) => {
    const holder = [...evaluator.modules.values()].find((m) => { for (let f = frame; f; f = f.up) if (f === m.frame) return true; return false; });
    if (!holder) return null;
    const d = world.binding(holder.path, node.binding);
    if (!d?.binding?.declarator || !names(d.path).has(d.binding.name) || patternIds(d.binding.declarator.id).length !== 1) return null;
    const init = d.binding.declarator.init, made = init?.type === "NewExpression" ? init.callee.name : init?.type === "CallExpression" && init.callee.type === "MemberExpression" ? init.callee.object.name : null;
    return ELEMENTS[made] ?? null;
  };
}
