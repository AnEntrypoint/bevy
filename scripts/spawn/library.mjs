import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, posix } from "node:path";
import { ORIGIN, ask, each, keep } from "./net.mjs";
import { listFiles, worldPathOf } from "./world.mjs";

const NAMES = ".names.json";
const STAMP = /^\/\/ ejected from [^\n]*? of Spawn's build ([\w-]+)\.[^\n]*\n/;

export class Library {
  constructor(root, names, fetchFile = null, build = "local") {
    this.root = root; this.build = build; this.fetchFile = fetchFile;
    this.paths = new Map(names.filter((name) => /\.\w+$/.test(name)).map((name) => [worldPathOf(name), name]));
    this.asked = 0; this.found = () => {};
  }
  static local(root) { return new Library(root, listFiles(root).filter((name) => /\.(m?js|wgsl|json|md)$/.test(name))); }
  has(path) { return this.paths.has(path); }
  here(path) { return existsSync(join(this.root, this.paths.get(path))); }
  bytes(path) { return readFileSync(join(this.root, this.paths.get(path))); }
  async need(paths) {
    const missing = [...new Set(paths)].filter((path) => this.has(path) && !this.here(path));
    if (!missing.length) return;
    if (!this.fetchFile) throw new Error(`${missing[0]}: not in the library folder`);
    this.asked += missing.length;
    await each(missing, async (path) => {
      const name = this.paths.get(path), text = await this.fetchFile(name, path);
      keep(join(this.root, name), text);
      await this.follow(name, String(text));
    });
  }
  async follow(from, text) {
    for (const [, spec] of text.matchAll(/\b(?:from|import)\s*\(?\s*["'](\.\.?\/[^"'\n]+\.(?:m?js|wgsl))["']/g)) {
      const name = posix.join(posix.dirname(from), spec), path = worldPathOf(name);
      if (name.startsWith("..") || this.paths.has(path)) continue;
      this.paths.set(path, name);
      try { await this.need([path]); this.found(name); } catch (error) { this.paths.delete(path); if (!/handed out nothing/.test(error.message)) throw error; }
    }
  }
}

function worldIds(game, given, tokenFile) {
  if (given) return [given];
  const list = join(dirname(tokenFile), "worlds.json");
  if (!existsSync(list)) throw new Error("no world id: give --world <id>, a world your token may read");
  const worlds = Object.entries(JSON.parse(readFileSync(list, "utf8")));
  let remote = "";
  try { remote = execFileSync("git", ["-C", game, "remote", "get-url", "origin"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }); } catch { remote = ""; }
  const at = remote.match(/\/(@[^/]+\/[^/]+?)(?:\.git)?\s*$/)?.[1], own = at && worlds.find(([name]) => name.endsWith(" " + at));
  const ids = [...new Set([own, ...worlds].filter(Boolean).map((world) => world[1]))];
  if (!ids.length) throw new Error("no world id: give --world <id>, a world your token may read");
  return ids;
}

const newest = (cache) => { const builds = existsSync(cache) ? readdirSync(cache).filter((name) => existsSync(join(cache, name, NAMES))) : []; return builds.sort((a, b) => statSync(join(cache, b, NAMES)).mtimeMs - statSync(join(cache, a, NAMES)).mtimeMs)[0]; };

const kept = (root) => [...new Set([...JSON.parse(readFileSync(join(root, NAMES), "utf8")), ...listFiles(root).filter((name) => /\.(m?js|wgsl|json|md)$/.test(name))])].sort();

export function openCached(cache) {
  const build = newest(cache);
  return build ? new Library(join(cache, build), kept(join(cache, build)), null, build) : new Library(cache, [], null, "none");
}

const born = (path) => { const at = statSync(path); return at.birthtimeMs || at.mtimeMs; };

export function cachedBuilds(cache) {
  if (!existsSync(cache)) return [];
  return readdirSync(cache).filter((name) => existsSync(join(cache, name, NAMES))).sort((a, b) => born(join(cache, b)) - born(join(cache, a)));
}

export const openBuild = (cache, build) => new Library(join(cache, build), kept(join(cache, build)), null, build);

export async function openLibrary({ game, cache, world, tokenFile = join(homedir(), ".spawn", "token"), refresh = false }) {
  const held = newest(cache);
  const stale = (library, why) => Object.assign(library, { stale: `${why}, so this was converted with the cached library build ${library.build}, which may be older than the one Spawn is at now` });
  if (!existsSync(tokenFile)) return held ? stale(openCached(cache), "There is no Spawn token") : new Library(cache, [], null, "none: no token, so only the game's own files");
  let door = null;
  const eject = async (name) => {
    door ??= { ids: worldIds(game, world, tokenFile), token: readFileSync(tokenFile, "utf8").trim() };
    let answer;
    for (;;) {
      answer = await ask(`${ORIGIN}/api/sdk/v1/${encodeURIComponent(door.ids[0])}/agent/verb/eject`, { method: "POST", headers: { authorization: `Bearer ${door.token}`, "content-type": "application/json" }, body: JSON.stringify({ args: [`library/${name}`] }) });
      if (answer.status !== 401 && answer.status !== 403) break;
      if (door.ids.length === 1) throw new Error(`the library door refused the token in ${tokenFile} (HTTP ${answer.status}): give --world <id> of a world this token was made for`);
      door.ids.shift();
    }
    try { return JSON.parse(answer.bytes.toString("utf8")); } catch { throw new Error(`library/${name}: the door answered HTTP ${answer.status} and no JSON`); }
  };
  const handed = async (name) => {
    const file = (await eject(name)).files?.[0];
    if (!file) throw new Error(`library/${name}: the door handed out nothing`);
    const build = STAMP.exec(file.text)?.[1];
    if (!build) throw new Error(`library/${name}: the door does not say which build of the library the file is from`);
    return { path: file.path, build, text: file.text.replace(STAMP, "") };
  };
  const listed = async () => {
    const said = await eject("index"), names = [...new Set([...String(said.text).matchAll(/`library\/([^`\s]+)`/g)].map((m) => m[1]))].sort();
    if (names.length < 100) throw new Error("the library door named too few files");
    return names;
  };
  const buildNow = async () => {
    for (const name of (held ? kept(join(cache, held)) : await listed()).filter((name) => /\.m?js$/.test(name)).slice(0, 5)) {
      try { return (await handed(name)).build; } catch (error) { if (!/handed out nothing/.test(error.message)) throw error; }
    }
    throw new Error("the library door handed out none of the files asked for its build");
  };
  let unasked = null;
  const build = await buildNow().catch((error) => { if (refresh || !held) throw error; unasked = error.message; return held; }), root = join(cache, build), list = join(root, NAMES);
  if (!existsSync(list)) keep(list, JSON.stringify(await listed()));
  const names = kept(root), library = new Library(root, names, async (name, path) => {
    const file = await handed(name);
    if (file.path !== path) throw new Error(`library/${name}: the door puts it at ${file.path}, not ${path}`);
    if (file.build !== build) throw Object.assign(new Error(`library/${name} is from Spawn's build ${file.build}, not ${build}: the library moved while converting`), { moved: true });
    return file.text;
  }, build);
  library.found = (name) => { names.push(name); keep(list, JSON.stringify(names.sort())); };
  return unasked === null ? library : stale(library, `Spawn could not be asked for its build (${unasked})`);
}
