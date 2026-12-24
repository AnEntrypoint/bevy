import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { extensionOf, fetchAssets } from "./assets.mjs";
import { literal } from "./literal.mjs";
import { sha } from "./net.mjs";
import { weigh } from "./publish-media.mjs";
import { reportText } from "./report.mjs";
import { buildOf, ignoreList, publisher, readme, workflow, writeSite } from "./site.mjs";

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const mb = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;
export function firstFiles({ files, media, cover, eager, out, names, lazy }) {
  const early = new Set(eager), late = new Set(lazy.filter((path) => !early.has(path)).map(out)), shown = new Set(cover ? [cover] : []);
  const code = [...files.keys()].filter((path) => path === "index.html" || (/^(game|spawn6?|shell|vendor)\//.test(path) && !path.startsWith("game/worker/") && !late.has(path)));
  for (const [name, at] of names) if (early.has(at.path) && media[name] && /\.(png|jpe?g|webp|pbr\.json)$/.test(name)) { shown.add(media[name]); if (name.endsWith(".pbr.json")) for (const map of Object.values(JSON.parse(files.get(media[name]).toString()).maps ?? {})) shown.add(map); }
  return { code: code.sort(), media: [...shown].sort() };
}


const git = (game, ...words) => { try { return execFileSync("git", ["-C", game, ...words], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim(); } catch { return ""; } };
export const originOf = (game) => { const url = git(game, "remote", "get-url", "origin").replace(/^https?:\/\/[^@/]*@/, "https://"); return url && `${url}\n${git(game, "rev-parse", "--show-prefix")}`; };

export function accountOf(game) {
  const name = git(game, "remote", "get-url", "origin").match(/\/@([^/]+)\//)?.[1];
  return name && name.length > 3 ? new RegExp(name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi") : null;
}

export async function laySite({ root, gameDir, outDir, said, say, game, world, page, engine, made, names, local, useOf, known, sidecars, maybe, gaps, isOwn, order, reached, out, worldText, index, hosts, notes, counts }) {
  const remote = said.media === "remote", assets = await fetchAssets(names.found, { cache: join(root, "target/spawn-assets"), offline: Boolean(said.offline), remote, useOf, known, sidecars, maybe, say });
  const files = new Map([...page, ...engine, ...made, ...assets.files]), media = { ...assets.media };
  const own = (path) => { const bytes = world.bytes(path), to = `media/${sha(bytes).slice(0, 24)}${extensionOf(path)}`; files.set(to, bytes); media[path] = to; };
  for (const set of assets.sets) for (const map of Object.values(JSON.parse(files.get(set).toString()).maps ?? {})) if (/^media\//.test(map)) media[map] = map;
  for (const path of local) own(path);
  let cover = "";
  if (game.cover) { if (!media[game.cover] && world.files.has(game.cover)) own(game.cover); cover = media[game.cover] ?? (/^https:\/\//.test(game.cover) ? game.cover : ""); }
  for (const f of assets.failed) gaps.push({ ...names.found.get(f.name.replace(/\.(rig|pbr\.json)$/, "")), ...names.found.get(f.name), what: `${f.name}: ${f.why}` });
  const missing = assets.missing.map((name) => ({ ...names.found.get(name), what: name }));
  for (const m of missing) if (isOwn(m.path)) gaps.push({ ...m, what: `${m.what}: the asset store has none` });
  files.set("game/media.mjs", `export default ${JSON.stringify(media, null, 1)};\n`);
  files.set("game/previews.mjs", `export default ${JSON.stringify(assets.previews, null, 1)};\n`);
  files.set("game/world.mjs", worldText({ media }));
  files.set("index.html", index(cover));
  const id = said.id ?? sha(originOf(gameDir) || game.name).slice(0, 12), build = buildOf(files);
  files.set("game/site.mjs", `import media from "./media.mjs";
import previews from "./previews.mjs";
export default { id: ${JSON.stringify(id)}, build: ${JSON.stringify(build)}, name: ${JSON.stringify(game.name)}, description: ${JSON.stringify(game.description)}, settings: ${literal(game.settings)}, media, previews };
`);
  const maker = accountOf(gameDir);
  if (maker) {
    let hidden = 0;
    for (const [path, bytes] of files) if (/^(game\/|index\.html$)/.test(path) && /\.(m?js|json|ya?ml|txt|md|csv|html|css|scene|wgsl)$/.test(path)) { const text = String(bytes), bare = text.replace(maker, "maker"); if (bare !== text) { files.set(path, bare); hidden++; } }
    if (hidden) notes.push(`The account name of the game's maker stands as "maker" in ${hidden} files`);
    for (const list of [gaps, notes]) list.forEach((one, i) => { list[i] = typeof one === "string" ? one.replace(maker, "maker") : { ...one, what: one.what.replace(maker, "maker") }; });
  }
  files.set(".nojekyll", "");
  files.set(".github/workflows/pages.yml", workflow(assets.later.length > 0));
  const later = assets.later.map((f) => { const name = f.names[0].replace(/(\.rig| \S+)$/, ""); return { ...f, ...(names.found.get(name) ?? names.found.get(name.replace(/\.pbr\.json$/, ""))) }; });
  const first = firstFiles({ files, media, cover, eager: order, out, names: names.found, lazy: reached });
  if (later.length) for (const [path, text] of publisher(root, { ...assets, first })) files.set(path, text);
  const ignored = ignoreList(assets.later);
  if (ignored) files.set(".gitignore", ignored);
  files.set("README.md", readme(game));
  if (said["without-engine"]) notes.push("Written without the engine: the page does not start.");
  files.set("CONVERSION.md", reportText({ game, gaps, hosts, missing, later, open: names.open.map((o) => ({ path: o.path, line: o.line, what: `\`${o.text.slice(0, 160).replace(/`/g, "'")}\`` })), notes, counts: { ...counts, "files in the site": files.size + 1, assets: Object.keys(media).length, build } }));
  const wrote = writeSite(outDir, files), sizes = new Map(later.filter((f) => f.bytes !== null).map((f) => [f.at, f.bytes])), load = weigh(outDir, first, sizes);
  say(`before the first frame a player loads ${mb(load.code)} of code and engine (compressed) and ${mb(load.media)} of pictures${later.length ? ", which publishing cuts to their previews" : ""}`);
  say(`${files.size} files, ${wrote} written to ${outDir}`);
  if (later.length) say(`${later.length} files are fetched when the site is published`);
  return { gaps, missing, later, files, media };
}
