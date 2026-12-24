import { walk } from "../spawn/ast.mjs";
import { cdnName } from "../../web/spawn6/read/shape.mjs";

const PICTURE = /\.(png|jpe?g|webp)$/i, COLOUR = /^(albedo|texture|emissiveMap|canvas|map|basecolor|diffuse)$/i, PLAIN = /^(normal|normalMap|roughness|roughnessMap|metalnessMap|metalness|alphaMap|height|heightMap|ao)$/i;

export function pictureUses(tree, paths, texts) {
  const uses = new Map(), sidecars = new Set();
  const see = (text, key, owner) => {
    const name = cdnName(text)?.replace(/[?#].*$/, "");
    if (!name || !PICTURE.test(name)) return;
    const kind = COLOUR.test(key) && owner ? "colour" : PLAIN.test(key) && owner ? "plain" : "other";
    uses.set(name, (uses.get(name) ?? new Set()).add(/^normal/i.test(key) && kind === "plain" ? "normal" : kind));
    if (kind === "colour" && (key === "albedo" ? owner.pbr !== false : Boolean(owner.pbr))) sidecars.add(`${name}.pbr.json`);
  };
  for (const { text, at, owner } of texts) see(text, String(at.findLast((k) => typeof k === "string") ?? ""), owner);
  for (const path of paths) walk(tree.module(path).ast, (n) => {
    if (n.type !== "ObjectExpression") { if (n.type === "Literal" && typeof n.value === "string") see(n.value, "", null); return; }
    const parts = Object.fromEntries(n.properties.filter((p) => p.type === "Property" && !p.computed).map((p) => [p.key.name ?? String(p.key.value), p.value]));
    const owner = { pbr: parts.pbr ? (parts.pbr.type === "Literal" ? parts.pbr.value : true) : undefined };
    for (const [key, value] of Object.entries(parts)) if (value.type === "Literal" && typeof value.value === "string") { see(value.value, key, owner); value.seen = true; }
  });
  for (const path of paths) walk(tree.module(path).ast, (n) => { if (n.type === "Literal") delete n.seen; });
  return { sidecars, useOf: (name) => {
    const bare = name.replace(/[?#].*$/, "");
    if (!PICTURE.test(bare)) return { kind: "file", halve: false, normal: false };
    const all = uses.get(bare) ?? new Set(["other"]);
    return { kind: all.size === 1 && all.has("colour") ? "colour" : "data", halve: !all.has("other"), normal: all.has("normal") };
  } };
}
