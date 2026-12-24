import { bare } from "./tree.mjs";
import { posix } from "node:path";
import { YamlError } from "../spawn/yaml.mjs";
import { PLACE, SCRIPTED, THING, WORLD } from "./words.mjs";

const CONFIG = "world.config.yaml";
const AWAY = [[["routing", "script"], "a site without a server has no list of open rooms, so a page opens its own room or the one of its invite link"], [["routing", "alwaysOn"], "nothing runs while no page is open"], [["buyables"], "a purchase needs Spawn's server, so nothing can be bought"]];
const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const SCRIPT = /\.m?js(#[\w$]+)?$/;

export function strings(value, see, at = [], owner = null) {
  if (typeof value === "string") see(value, at, owner);
  else if (Array.isArray(value)) value.forEach((v, i) => strings(v, see, [...at, i], owner));
  else if (isMap(value)) for (const [k, v] of Object.entries(value)) strings(v, see, [...at, k], value);
}

export function readGame(tree) {
  const problems = [], refs = [], places = {}, lines = {}, mods = {}, sims = { world: null, places: {} }, ui = { world: null, places: {} }, texts = [];
  const say = (path, line, what, runs = true) => problems.push({ path, line, what, runs });
  const has = (path) => (tree.files.has(path) ? path : null);
  const read = (path) => { try { return tree.data(path); } catch (error) { const m = error instanceof YamlError && error.message.match(/:(\d+): (.*)$/s); say(path, m ? Number(m[1]) : 1, m ? m[2] : error.message); return null; } };
  const near = (said, at) => { for (let n = at.length; n > 0; n--) { const line = said.line(...at.slice(0, n)); if (line) return line; } return 1; };
  const refer = (path, said, value, base = []) => strings(value, (text, at, owner) => {
    texts.push({ text, path, line: near(said, [...base, ...at]), at: [...base, ...at], owner });
    if (!SCRIPT.test(bare(text)) || /\s/.test(text.trim())) return;
    const line = near(said, [...base, ...at]), to = tree.named(text, path), key = at.findLast((k) => typeof k === "string");
    if (to) refs.push({ path: to, from: path, line, name: text.split("#")[1] ?? "" });
    else if (SCRIPTED.has(key) || at.includes("behavior") || at.includes("behaviors")) say(path, line, `${text}: no such script in the game`);
  });
  const keys = (path, said, value, known, base, what) => { for (const key of Object.keys(value)) if (!known.has(key.split(".")[0])) say(path, said.line(...base, key), `${key}: not a setting of ${what}`); };

  const top = has(CONFIG) ? read(CONFIG) : null, config = isMap(top?.value) ? top.value : {};
  if (!top) say(CONFIG, 0, "the game has no world.config.yaml");
  else { keys(CONFIG, top, config, WORLD, [], CONFIG); refer(CONFIG, top, config); for (const [at, why] of AWAY) if (at.reduce((v, k) => (isMap(v) ? v[k] : undefined), config) !== undefined) say(CONFIG, near(top, at), `${at.join(".")}: ${why}`, false); }

  const thing = (path, said, spec, at) => {
    if (!isMap(spec)) { say(path, near(said, at), `${at.at(-1)}: not a thing with its properties`); return; }
    keys(path, said, spec, THING, at, "a thing");
    if (Array.isArray(spec.children)) spec.children.forEach((child, i) => thing(path, said, child, [...at, "children", i]));
  };
  const names = [...new Set([...tree.files].map((p) => p.match(/^places\/([^/]+)\//)?.[1]).filter(Boolean))].sort();
  for (const place of names) {
    const folder = `places/${place}`, file = has(`${folder}/config.yaml`), said = file && read(file), own = isMap(said?.value) ? said.value : {}, rows = [];
    if (said) { keys(file, said, own, PLACE, [], "a place"); if (own.returnDoor !== undefined) say(file, said.line("returnDoor"), "returnDoor: there is no other world on this site to return to", false); refer(file, said, own); if (Array.isArray(own.objects)) own.objects.forEach((spec, i) => thing(file, said, spec, ["objects", i])); }
    for (const path of [...tree.files].filter((p) => posix.dirname(p) === `${folder}/cells` && /\.scene$/.test(p)).sort()) {
      const cell = read(path);
      if (!cell || cell.value === null) continue;
      if (!isMap(cell.value)) { say(path, 1, "not things by their names"); continue; }
      for (const [key, spec] of Object.entries(cell.value)) {
        const id = String(spec?.id ?? key), line = cell.line(key);
        thing(path, cell, spec, [key]);
        if (!isMap(spec)) continue;
        if (lines[`${place}/${id}`]) say(path, line, `${id}: also in ${lines[`${place}/${id}`].join(":")}`);
        lines[`${place}/${id}`] = [path, line];
        rows.push({ ...spec, id });
      }
      refer(path, cell, cell.value);
    }
    places[place] = { config: own, rows };
    const sim = has(`${folder}/sim.js`), screen = tree.named(String(own.ui?.render ?? `${folder}/ui.js`), CONFIG);
    if (sim) { sims.places[place] = sim; refs.push({ path: sim, from: sim, line: 1, name: "" }); }
    if (screen) { ui.places[place] = screen; refs.push({ path: screen, from: screen, line: 1, name: "" }); }
  }
  if (config.defaultPlace !== undefined && !places[config.defaultPlace]) say(CONFIG, top.line("defaultPlace"), `${config.defaultPlace}: no such place`);

  sims.world = has("sim.js");
  ui.world = config.ui?.render ? tree.named(String(config.ui.render), CONFIG) : has("ui.js");
  const db = has("scripts/db.js");
  for (const path of [sims.world, ui.world, db]) if (path) refs.push({ path, from: path, line: 1, name: "" });

  for (const file of [...tree.files].filter((p) => /^mods\/[^/]+\/mod\.json$/.test(p))) {
    const said = read(file), folder = posix.dirname(file);
    if (!isMap(said?.value)) continue;
    const into = (v, key) => {
      if (Array.isArray(v)) return v.map((x) => into(x, key));
      if (isMap(v)) return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, into(x, k)]));
      if (typeof v !== "string" || !SCRIPT.test(v)) return v;
      const to = tree.named(v, file);
      if (!to) { if (SCRIPTED.has(key)) say(file, 1, `${v}: no such script in the mod`); return v; }
      refs.push({ path: to, from: file, line: 1, name: v.split("#")[1] ?? "" });
      return v.includes("#") ? `${to}#${v.split("#")[1]}` : to;
    };
    mods[posix.basename(folder)] = into(said.value, "");
    strings(said.value, (text) => texts.push({ text, path: file, line: 1, at: [] }));
  }
  const name = String(config.name || "") || "Untitled";
  return { config, places, lines, mods, sims, ui, db, refs, texts, problems, name, description: String(config.description || ""), cover: config.cover ? String(config.cover) : "", settings: isMap(config.settings) ? config.settings : {} };
}
