import { existsSync, readFileSync, statSync } from "node:fs";
import { extname, join } from "node:path";
import { walk } from "./ast.mjs";
import { ORIGIN, Shelf, each, keep, measure, sha } from "./net.mjs";
import { SHOWN, mapUse, standIn } from "./pictures.mjs";
import { staticName } from "./rules.mjs";

export const REMOTE_FROM = 256 * 1024;
const CODE = /\.(m?js|cjs|ya?ml|py|cpp|c|h|ts|html|sh)$/, WORDS = /\.(md|txt|bin)$/, HEAVY = /\.(png|glb|gltf|hdr|exr|wav|mp4|webm)([?#].*)?$/;
const DOCUMENT = /\.(md|markdown|txt|rst|adoc|pdf|docx?)$/i;
const namedIn = (text, file) => (DOCUMENT.test(file) ? ['"', "'", "`"].some((q) => text.includes(q + file + q)) : text.includes(file));
const MAKER_NOTES = /^(workshop\/|[^/]*\.md$|architecture\.txt$|mods\/.*\.md(\.txt)?$)|(^|\/)(AGENTS|CLAUDE)(\.md)?(\.txt)?$/i;
const extensionOf = (name) => { const bare = name.replace(/[?#].*$/, ""); return /\.clip\.\d+$/.test(bare) ? ".bin" : /\.pbr\.json$/.test(bare) ? ".json" : extname(bare).toLowerCase().replace(/[^.\w]/g, "") || ".bin"; };

export function worldFiles(world, paths, blocks) {
  const wanted = new Map(), held = [...world.files].filter((p) => !CODE.test(p)), said = [];
  for (const path of paths) {
    const m = world.module(path);
    said.push([path, m.text]);
    walk(m.ast, (n) => {
      if (n.type !== "CallExpression" || n.callee.type !== "MemberExpression" || n.callee.object.name !== "files" || n.callee.object.binding || !["bytes", "url", "nears"].includes(staticName(n.callee))) return;
      const a = n.arguments[0];
      if (a?.type === "Literal" && typeof a.value === "string" && !a.value.startsWith("cdn/") && staticName(n.callee) !== "nears" && world.has(a.value)) wanted.set(a.value, { path, line: n.loc.start.line });
    });
  }
  for (const b of blocks) said.push([b.file, JSON.stringify(b.props)]);
  for (const file of held.filter((p) => !MAKER_NOTES.test(p))) {
    const folder = file.includes("/") ? file.slice(0, file.lastIndexOf("/") + 1) : null;
    for (const [path, text] of said) {
      if (namedIn(text, file) || (WORDS.test(file) && folder && (text.includes(`"${folder}"`) || text.includes(`'${folder}'`)))) { if (!wanted.has(file)) wanted.set(file, { path, line: 0 }); break; }
    }
  }
  return wanted;
}

export async function fetchAssets(names, { cache, offline = false, remote = false, useOf = () => ({ kind: "file", halve: false, normal: false }), known = new Map(), sidecars = new Set(), maybe = new Set(), say = () => {} }) {
  const media = {}, files = new Map(), missing = [], failed = [], later = new Map(), sets = new Set(), previews = {}, shelf = new Shelf(cache);
  const lay = (bytes, extension) => { const at = `media/${sha(bytes).slice(0, 24)}${extension}`; files.set(at, bytes); return at; };
  const heavy = (name) => (HEAVY.test(name) ? 1 : 0);
  const held = (key) => { const path = shelf.at(key); return existsSync(path) && (statSync(path).size > 0 || offline) ? readFileSync(path) : null; };
  const heldShown = (key) => { const path = `${shelf.at(key)}.shown`; return existsSync(path) ? readFileSync(path) : null; };
  const door = async (key, url) => {
    const here = held(key);
    if (here) return here.length > 0 ? here : null;
    if (offline) throw new Error("not in the cache, and --offline forbids to fetch it");
    const path = await shelf.bring(key, url);
    return path && readFileSync(path);
  };
  const aboutOf = async (key, url) => {
    const path = `${shelf.at(key)}.head`;
    if (existsSync(path)) return JSON.parse(readFileSync(path, "utf8"));
    if (offline) return { bytes: known.get(key) ?? null, etag: "" };
    const about = await measure(url);
    keep(about ? path : shelf.at(key), about ? JSON.stringify(about) : Buffer.alloc(0));
    return about;
  };
  const place = async (name, key, url, extension, use) => {
    const here = remote ? held(key) : null, optional = name.endsWith(".glb.rig") || maybe.has(name);
    if (!remote || (here && here.length <= REMOTE_FROM) || (!here && !offline && !heavy(key) && !optional)) { const bytes = await door(key, url); return bytes && lay(bytes, extension); }
    const about = here ? { bytes: here.length, sha256: sha(here) } : await aboutOf(key, url);
    if (!about) return null;
    const shown = here ? null : heldShown(key), stand = here || optional ? null : shown ? { bytes: shown, what: SHOWN } : standIn(key, use), at = here ? lay(here, extension) : `media/${sha(/^"/.test(about.etag) && about.bytes ? `${about.etag} ${about.bytes}` : url).slice(0, 24)}${extension}`;
    if (stand) { files.set(at, stand.bytes); if (about.wide && !shown) previews[at] = { at, wide: about.wide, high: about.high }; }
    const was = later.get(at);
    if (was) { was.names.push(name); if (use.kind === "data") was.kind = "data"; was.halve &&= use.halve; was.normal ||= use.normal ?? false; } else later.set(at, { names: [name], at, from: url, bytes: about.bytes, ...(about.sha256 ? { sha256: about.sha256 } : {}), kind: use.kind, halve: use.halve, normal: use.normal ?? false, ...(optional ? { optional } : {}), here: here ? "itself" : stand?.what ?? "nothing" });
    return optional && !here ? null : at;
  };
  const all = [...names.keys(), ...[...sidecars].filter((name) => !names.has(name))];
  for (const name of [...all]) if (/\.glb$/.test(name)) all.push(`${name}.rig`);
  all.sort((a, b) => heavy(a) - heavy(b));
  let done = 0;
  const clock = setInterval(() => say(`${done} of ${all.length} assets`), 20000);
  const one = async (name) => {
    try {
      const url = `${ORIGIN}/core/_/${name}`;
      if (!/\.pbr\.json$/.test(name)) {
        const at = await place(name, name, url, extensionOf(name), useOf(name));
        if (at) media[name] = at; else if (!name.endsWith(".glb.rig") && !maybe.has(name)) missing.push(name);
        done++;
        return;
      }
      if (remote && offline && !held(name)) {
        const at = `media/${sha(url).slice(0, 24)}.json`;
        if (sidecars.has(name)) { later.set(at, { names: [name], at, from: url, bytes: null, kind: "set", halve: false, normal: false, optional: true, here: "nothing" }); done++; return; }
        files.set(at, Buffer.from(JSON.stringify({ maps: { basecolor: lay(standIn("set.png", useOf(name.replace(/\.pbr\.json$/, ""))).bytes, ".png") } })));
        sets.add(at);
        later.set(at, { names: [name], at, from: url, bytes: null, kind: "set", halve: false, normal: false, here: "a plain grey surface" });
        media[name] = at; done++;
        return;
      }
      const bytes = await door(name, url);
      done++;
      if (!bytes) { if (!sidecars.has(name)) missing.push(name); return; }
      const set = JSON.parse(bytes.toString("utf8"));
      for (const [k, said] of Object.entries(set.maps ?? {})) {
        if (typeof said !== "string") continue;
        const from = said.startsWith("cdn/") ? `${ORIGIN}/core/_/${said}` : said;
        if (!/^https:\/\//.test(from)) throw new Error(`its map ${k} lies nowhere`);
        const at = await place(`${name} ${k}`, from, from, extensionOf(new URL(from).pathname), mapUse(k));
        if (!at) throw new Error(`its map ${k} is not there`);
        set.maps[k] = at;
      }
      sets.add((media[name] = lay(Buffer.from(JSON.stringify(set)), ".json")));
    } catch (error) { if (!sidecars.has(name) && !maybe.has(name)) failed.push({ name, why: error.message }); }
  };
  const clipsOf = async (name) => {
    try {
      const glb = name.slice(0, -".rig".length), bytes = await door(name, `${ORIGIN}/core/_/${name}`);
      for (let k = 0; k < (bytes ? JSON.parse(bytes.toString("utf8")).clips?.length ?? 0 : 0); k++) clips.push(`${glb}.clip.${k}`);
    } catch (error) { failed.push({ name, why: "its clips are not known: " + error.message }); }
  };
  const clips = [];
  try {
    await each(all, one);
    await each(all.filter((name) => name.endsWith(".glb.rig") && (!offline || held(name))), clipsOf);
    all.push(...clips);
    await each(clips, one);
  } finally { clearInterval(clock); }
  return { media: Object.fromEntries(Object.entries(media).sort(([a], [b]) => (a < b ? -1 : 1))), files, missing, failed, previews, later: [...later.values()].sort((a, b) => (a.at < b.at ? -1 : 1)), sets: [...sets].sort() };
}
export { extensionOf };
