import { existsSync, readFileSync } from "node:fs";
import { extname, join } from "node:path";
import { walk } from "./ast.mjs";
import { ORIGIN, ask, each, keep, sha } from "./net.mjs";
import { staticName } from "./rules.mjs";

const CODE = /\.(m?js|cjs|ya?ml|py|cpp|c|h|ts|html|sh)$/, WORDS = /\.(md|txt|bin)$/;
const extensionOf = (name) => { const bare = name.replace(/[?#].*$/, ""); return /\.pbr\.json$/.test(bare) ? ".json" : extname(bare).toLowerCase().replace(/[^.\w]/g, "") || ".bin"; };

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
  for (const file of held) {
    const folder = file.includes("/") ? file.slice(0, file.lastIndexOf("/") + 1) : null;
    for (const [path, text] of said) {
      if (text.includes(file) || (WORDS.test(file) && folder && (text.includes(`"${folder}"`) || text.includes(`'${folder}'`)))) { if (!wanted.has(file)) wanted.set(file, { path, line: 0 }); break; }
    }
  }
  return wanted;
}

export async function fetchAssets(names, { cache, say = () => {} }) {
  const media = {}, files = new Map(), missing = [], failed = [];
  const lay = (bytes, extension) => { const at = `media/${sha(bytes).slice(0, 24)}${extension}`; files.set(at, bytes); return at; };
  const door = async (key, url) => {
    const path = join(cache, sha(key).slice(0, 2), sha(key));
    if (existsSync(path)) return readFileSync(path);
    const answer = await ask(url, {}, { ms: 180000 });
    if (answer.status === 204 || answer.status === 404 || answer.status === 410 || answer.bytes.length === 0) return null;
    if (answer.status !== 200 || /text\/html/.test(answer.headers.get("content-type") ?? "")) throw new Error(`HTTP ${answer.status}`);
    const length = Number(answer.headers.get("content-length"));
    if (length > 0 && !answer.headers.get("content-encoding") && length !== answer.bytes.length) throw new Error("cut short");
    keep(path, answer.bytes);
    return answer.bytes;
  };
  const all = [...names.keys()];
  for (const name of [...all]) if (/\.glb$/.test(name)) all.push(`${name}.rig`);
  let done = 0;
  await each(all, async (name) => {
    try {
      const bytes = await door(name, `${ORIGIN}/core/_/${name}`);
      if (++done % 100 === 0) say(`${done} of ${all.length} assets`);
      if (!bytes) { if (!name.endsWith(".glb.rig")) missing.push(name); return; }
      if (!/\.pbr\.json$/.test(name)) { media[name] = lay(bytes, extensionOf(name)); return; }
      const set = JSON.parse(bytes.toString("utf8"));
      for (const [k, url] of Object.entries(set.maps ?? {})) {
        if (typeof url !== "string") continue;
        const from = url.startsWith("cdn/") ? `${ORIGIN}/core/_/${url}` : url;
        if (!/^https:\/\//.test(from)) throw new Error(`its map ${k} lies nowhere`);
        const map = await door(from, from);
        if (!map) throw new Error(`its map ${k} is not there`);
        set.maps[k] = lay(map, extensionOf(new URL(from).pathname));
      }
      media[name] = lay(Buffer.from(JSON.stringify(set)), ".json");
    } catch (error) { failed.push({ name, why: error.message }); }
  });
  return { media: Object.fromEntries(Object.entries(media).sort(([a], [b]) => (a < b ? -1 : 1))), files, missing, failed };
}
export { extensionOf };
