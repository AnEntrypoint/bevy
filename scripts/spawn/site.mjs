import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, extname, join, posix } from "node:path";
import { exportsOf, parse, walk } from "./ast.mjs";
import { sha } from "./net.mjs";
import { literal } from "./literal.mjs";
import { SHOWN, standsIn } from "./pictures.mjs";
import { listFiles } from "./world.mjs";

const LIST = "spawn-files.json";
const escaped = (text) => String(text).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

const isShipped = (name) => !/(^|\/)(test|fixtures)\//.test(name) && !/\.(test|check)\.mjs$/.test(name) && !/(^|\/)contract\.mjs$/.test(name) && !/\.(md|map)$/.test(name);
const SEVEN = (web) => [...listFiles(join(web, "spawn")).filter((name) => !/(^|\/)(engine|lib)\//.test(name) && isShipped(name) && name !== "device/index.html").map((name) => `spawn/${name}`), ...["net", "peer-links", "seat-key", "steady-clock"].map((name) => `shell/${name}.mjs`)];
export const SIX = (web) => [...listFiles(join(web, "spawn6")).filter((name) => isShipped(name) && name !== "page/index.html").map((name) => `spawn6/${name}`), ...["shell.mjs", "me.mjs", "site.mjs", "sound.mjs", "store.mjs", "natives.mjs", "again.mjs", "page.css"].map((name) => `spawn/device/${name}`)];

export function pageFiles(root, lacks = [], { seeds = SEVEN, without = [] } = {}) {
  const web = join(root, "web"), out = new Map(), queue = [];
  const take = (path) => { if (without.some((folder) => path.startsWith(folder))) return true; if (!out.has(path) && existsSync(join(web, path))) { out.set(path, readFileSync(join(web, path))); if (/\.m?js$/.test(path) && !path.startsWith("vendor/")) queue.push(path); return true; } return out.has(path); };
  const folder = (dir) => { for (const name of listFiles(join(web, dir))) if (!name.endsWith(".map")) take(`${dir}/${name}`); };
  for (const path of seeds(web)) if (!take(path)) lacks.push({ path: `web/${path}`, line: 0, what: "is not there" });
  while (queue.length) {
    const path = queue.pop(), text = out.get(path).toString("utf8");
    walk(parse(text, `web/${path}`), (n) => {
      if (n.type === "Literal" && typeof n.value === "string" && /^\.\.?\/[\w./-]+\.\w+$/.test(n.value)) {
        const to = posix.normalize(posix.join(posix.dirname(path), n.value));
        if (to.startsWith("game/") || to.startsWith("..") || to.startsWith("spawn/engine/")) return;
        if (!take(to) && n.up === undefined && /\.m?js$/.test(to) && /^spawn6?\//.test(to)) lacks.push({ path: `web/${path}`, line: n.loc.start.line, what: `${n.value} is not there` });
        const kit = to.match(/^vendor\/[\w-]+\//)?.[0];
        if (kit) folder(kit.slice(0, -1));
      }
    });
  }
  return out;
}

export function provided(root, folder = "web/spawn") {
  const web = join(root, folder), known = new Map();
  const names = (file, seen = new Set()) => {
    if (known.has(file)) return known.get(file);
    if (seen.has(file) || !existsSync(join(web, file))) return null;
    seen.add(file);
    const e = exportsOf(parse(readFileSync(join(web, file), "utf8"), file)), out = new Set(e.names.keys());
    for (const s of e.stars) for (const k of names(posix.normalize(posix.join(posix.dirname(file), s)), seen) ?? []) out.add(k);
    known.set(file, out);
    return out;
  };
  return names;
}

export function worldModule({ game, properties, types, reach, absent, out, order }) {
  const from = (path) => JSON.stringify(`./${posix.relative("game", out(path))}`);
  const props = Object.entries(properties).map(([name, p]) => `${JSON.stringify(name)}:${literal(p)}`).join(",\n");
  return `import site from "./site.mjs";
export default {
id: site.id, build: site.build,
name: ${JSON.stringify(game.name)},
tools: ${literal(game.tools.map(({ path, later, unlisted }) => ({ path, later, ...(unlisted ? { unlisted } : {}) })))},
parts: ${literal(game.parts)},
properties: {
${props}
},
types: ${literal(types)},
blocks: [
${game.blocks.map((b) => literal(b)).join(",\n")}
],
places: ${literal(game.places)},
database: ${literal(game.database)},
config: ${literal(game.config)},
absent: ${literal(absent)},
media: site.media,
all: () => import("./all.mjs"),
order: ${literal(order)},
load: {
${order.concat([...reach.lazies.keys()]).map((path) => `${JSON.stringify(path)}: () => import(${from(path)})`).join(",\n")}
},
};
`;
}

export function indexPage(root, { name, description, cover }, file = "web/spawn/device/index.html") {
  const page = readFileSync(join(root, file), "utf8"), said = { title: name, description, lang: "en", cover: cover || "data:," };
  return page.replace(/\{\{(\w+)\}\}/g, (all, key) => (key in said ? escaped(said[key]) : all));
}

export const workflow = (remote) => `name: pages
on:
  push:
    branches: [main]
  workflow_dispatch:
permissions:
  contents: ${remote ? "write" : "read"}
  pages: write
  id-token: write
concurrency:
  group: pages
  cancel-in-progress: true
jobs:
  deploy:
    runs-on: ubuntu-latest
    environment:
      name: github-pages
      url: \${{ steps.deployment.outputs.page_url }}
    steps:
      - uses: actions/checkout@v4
${remote ? `      - run: sudo apt-get update -q && sudo apt-get install -yq webp
      - run: node .github/publish-media.mjs .
        env:
          GITHUB_TOKEN: \${{ github.token }}
` : ""}      - uses: actions/configure-pages@v5
      - uses: actions/upload-pages-artifact@v3
        with:
          path: .
      - id: deployment
        uses: actions/deploy-pages@v4
`;

export const publisher = (root, { later, sets, first }) => [
  ["media.json", JSON.stringify({ sets, first, standIns: later.filter(standsIn).map(({ at }) => at), files: later.map(({ here, ...one }) => one) }, null, 1) + "\n"],
  [".github/publish-media.mjs", readFileSync(join(root, "scripts/spawn/publish-media.mjs"))],
];
export const ignoreList = (later) => later.filter((f) => f.here === "itself" || f.here === SHOWN).map((f) => `/${f.at}\n`).join("");

export const readme = ({ name, description }) => `# ${name}

${description ? description + "\n\n" : ""}This site was made by the Spawn converter of https://github.com/AnEntrypoint/bevy and runs on bevy, avian and wireweave. Do not edit it: change the game and convert it again.

Open index.html from any web server, or turn on GitHub Pages for this repository with GitHub Actions as its source. It needs a browser with WebGPU. All addresses are relative, so it runs under any path.

What was carried over, and what was not, is in CONVERSION.md.
`;

export function buildOf(files) { const all = [...files].filter(([path]) => /^(game|spawn6?)\//.test(path)).sort(([a], [b]) => (a < b ? -1 : 1)); return sha(all.map(([path, bytes]) => path + "\0" + sha(bytes)).join("\n")).slice(0, 16); }

export function writeSite(out, files) {
  const list = join(out, LIST), before = existsSync(list) ? JSON.parse(readFileSync(list, "utf8")) : [], names = [...files.keys()].sort();
  for (const name of before) if (typeof name === "string" && !files.has(name) && !name.startsWith("/") && !name.split("/").includes("..")) rmSync(join(out, name), { force: true });
  let wrote = 0;
  for (const name of names) {
    const path = join(out, name), bytes = Buffer.from(files.get(name));
    if (existsSync(path) && readFileSync(path).equals(bytes)) continue;
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, bytes); wrote++;
  }
  writeFileSync(list, JSON.stringify(names, null, 1) + "\n");
  return wrote;
}
export { extname };
