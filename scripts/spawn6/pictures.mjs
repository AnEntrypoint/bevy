import { walk } from "../spawn/ast.mjs";
import { cdnName } from "../../web/spawn6/read/shape.mjs";

const PICTURE = /\.(png|jpe?g|webp)$/i, COLOUR = /^(albedo|texture|emissiveMap|canvas|map|basecolor|diffuse)$/i, PLAIN = /^(normal|normalMap|roughness|roughnessMap|metalnessMap|metalness|alphaMap|height|heightMap|ao)$/i;
const CUT_ROLE = /^(sprite|particle|decal|billboard|flipbook)s?$/i, SURFACE_ROLE = /^materials?$/, STORED_AS_SURFACE = /^cdn\/texture-/;
const isCut = (owner, role) => CUT_ROLE.test(role) || ["transparent", "alphaTest", "alphaMap"].some((key) => Boolean(owner?.[key]));
const roleOf = (n) => (n.type === "Property" && !n.computed ? [n.value, n.key.name ?? String(n.key.value)] : n.type === "AssignmentExpression" && n.left.type === "MemberExpression" && !n.left.computed ? [n.right, n.left.property.name] : null);

export function pictureUses(tree, paths, texts) {
  const uses = new Map(), sidecars = new Set(), surfaces = new Set(), cuts = new Set();
  const see = (text, key, owner, role = "") => {
    const name = cdnName(text)?.replace(/[?#].*$/, "");
    if (!name || !PICTURE.test(name)) return;
    const kind = COLOUR.test(key) && owner ? "colour" : PLAIN.test(key) && owner ? "plain" : "other";
    uses.set(name, (uses.get(name) ?? new Set()).add(/^normal/i.test(key) && kind === "plain" ? "normal" : kind));
    if (isCut(owner, role)) cuts.add(name);
    else if (key === "albedo" || STORED_AS_SURFACE.test(name) || (kind === "colour" && (owner.pbr || SURFACE_ROLE.test(role)))) surfaces.add(name);
    if (kind === "colour" && (key === "albedo" ? owner.pbr !== false : Boolean(owner.pbr))) sidecars.add(`${name}.pbr.json`);
  };
  for (const { text, at, owner } of texts) { const [key = "", role = ""] = at.filter((k) => typeof k === "string").reverse(); see(text, key, owner, role); }
  const roles = new Map();
  for (const path of paths) walk(tree.module(path).ast, (n) => {
    const named = roleOf(n);
    if (named?.[0]?.type === "ObjectExpression") roles.set(...named);
    if (n.type === "CallExpression" && n.callee.type === "MemberExpression" && n.callee.property.name === "albedo" && n.arguments[0]?.type === "Literal" && typeof n.arguments[0].value === "string") see(n.arguments[0].value, "albedo", null);
    if (n.type !== "ObjectExpression") { if (n.type === "Literal" && typeof n.value === "string" && !n.seen) see(n.value, "", null); return; }
    const parts = Object.fromEntries(n.properties.filter((p) => p.type === "Property" && !p.computed).map((p) => [p.key.name ?? String(p.key.value), p.value]));
    const owner = { pbr: parts.pbr ? (parts.pbr.type === "Literal" ? parts.pbr.value : true) : undefined, ...Object.fromEntries(["transparent", "alphaTest", "alphaMap"].filter((key) => parts[key]).map((key) => [key, parts[key].type === "Literal" ? parts[key].value : true])) };
    for (const [key, value] of Object.entries(parts)) if (value.type === "Literal" && typeof value.value === "string") { see(value.value, key, owner, roles.get(n)); value.seen = true; }
  });
  for (const path of paths) walk(tree.module(path).ast, (n) => { if (n.type === "Literal") delete n.seen; });
  return { sidecars, useOf: (name) => {
    const bare = name.replace(/[?#].*$/, "");
    if (!PICTURE.test(bare)) return { kind: "file", halve: false, normal: false };
    const all = uses.get(bare) ?? new Set(["other"]);
    return { kind: all.size === 1 && all.has("colour") ? "colour" : "data", halve: !all.has("other"), normal: all.has("normal"), surface: surfaces.has(bare) && !cuts.has(bare) };
  } };
}
