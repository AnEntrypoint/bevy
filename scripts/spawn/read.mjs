import { posix } from "node:path";
import { YamlError, readYaml } from "./yaml.mjs";

const WORLD = "world.yml", CONFIG = "world.config.yaml", IMPORT_RECORD = "world.facts.yaml";
const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const CONFIG_KEYS = new Set(["name", "description", "cover", "settings", "places", "engine", "borrowing", "achievements", "leaderboards"]);
const SERVER_KEYS = { sell: "a shop needs Spawn's server" };

export function readGame(world) {
  const problems = [], tools = [], parts = {}, blocks = [], given = new Map(), scopes = [];
  const say = (path, line, what, runs = true) => problems.push({ path, line, what, runs });
  const read = (path) => { try { return readYaml(world.text(path), path); } catch (error) { if (!(error instanceof YamlError)) throw error; const m = error.message.match(/:(\d+): (.*)$/s); say(path, Number(m?.[1] ?? 0), m?.[2] ?? error.message); return null; } };
  const list = (path, folder) => {
    const said = read(path);
    if (!said || said.value === null) return { map: {}, found: [] };
    if (!isMap(said.value)) { say(path, 1, "not a map of settings"); return { map: {}, found: [] }; }
    const found = [], all = said.value.tools ?? [];
    if (!Array.isArray(all)) say(path, said.line("tools"), "tools is not a list");
    else all.forEach((entry, i) => {
      const line = said.line("tools", i) || said.line("tools");
      if (typeof entry !== "string") return say(path, line, `the tool ${JSON.stringify(entry)} is not a name`);
      const later = /^later\s+/.test(entry), name = entry.replace(/^later\s+/, "").trim(), to = (folder && world.resolve(`./${name}`, `${folder}/part.yml`)) || world.resolve(name, path);
      if (!to || !/\.m?js$/.test(to)) return say(path, line, `the tool "${name}": no such file in the game or the library`);
      if (found.some((t) => t.path === to)) return say(path, line, `the tool "${name}" is listed twice`);
      return found.push({ path: to, later, name });
    });
    return { map: said.value, found, said };
  };

  if (!world.files.has(WORLD)) say(WORLD, 0, "the game has no world.yml");
  const top = world.files.has(WORLD) ? list(WORLD, "") : { map: {}, found: [] };
  tools.push(...top.found);
  for (const key of Object.keys(top.map)) if (!["tools", "engine", "name", "description"].includes(key)) say(WORLD, top.said.line(key), `${key}: not a setting of world.yml`);
  const config = world.files.has(CONFIG) ? read(CONFIG) : null, settings = isMap(config?.value) ? config.value : {};
  for (const key of Object.keys(settings)) {
    if (key in SERVER_KEYS) say(CONFIG, config.line(key), `${key}: ${SERVER_KEYS[key]}`, false);
    else if (!CONFIG_KEYS.has(key)) say(CONFIG, config.line(key), `${key}: not a setting this converter knows`, false);
  }

  for (const path of world.files) {
    if (!/\.ya?ml$/.test(path) || path === WORLD || path === CONFIG || path === IMPORT_RECORD) continue;
    if (posix.basename(path) === "part.yml") {
      const folder = posix.dirname(path), part = list(path, folder);
      parts[folder] = part.found.map((t) => t.path); scopes.push(folder);
      tools.push(...part.found.filter((t) => !tools.some((o) => o.path === t.path)));
      for (const key of Object.keys(part.map)) if (key !== "tools") say(path, part.said.line(key), `${key}: not a setting of part.yml`);
      continue;
    }
    const said = read(path);
    if (!said || said.value === null) continue;
    if (!isMap(said.value)) { say(path, 1, "not blocks of things"); continue; }
    for (const [key, block] of Object.entries(said.value)) {
      const line = said.line(key), props = {};
      let per = null, hidden = false;
      if (block !== null && !isMap(block)) { say(path, line, `${key}: not a thing with its properties`); continue; }
      for (const [name, value] of Object.entries(block ?? {})) {
        const at = said.line(key, name);
        if (name === "per") { if (value === "player" || (Array.isArray(value) && value.length === 2 && value[0] === "player" && ["room", "slot"].includes(value[1]))) per = value; else say(path, at, `per: ${JSON.stringify(value)}: say player, [player, room] or [player, slot]`); continue; }
        if (name === "private") { hidden = value === true; if (hidden && !Array.isArray(block.per)) say(path, at, "private: true needs per: [player, room] or per: [player, slot]"); continue; }
        props[name] = value;
        const to = world.property(name);
        if (!to && name !== "player") say(path, at, `${name}: no file has this property`);
        else if (!given.has(name)) given.set(name, { path, line: at });
      }
      blocks.push({ file: path, name: key, key: `${path}/${key}`, per, private: hidden, line, props });
    }
  }
  const name = String(settings.name || top.map.name || "") || "Untitled", description = String(settings.description || top.map.description || "");
  return { tools, parts, blocks, given, problems, name, description, cover: settings.cover ? String(settings.cover) : "", settings: isMap(settings.settings) ? settings.settings : {}, places: isMap(settings.places) ? settings.places : {}, database: world.files.has("database.sql") ? world.text("database.sql") : null, config: { achievements: settings.achievements ?? null, leaderboards: settings.leaderboards ?? null } };
}
