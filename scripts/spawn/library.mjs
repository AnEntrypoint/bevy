import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { ORIGIN, ask, each, keep } from "./net.mjs";
import { listFiles, worldPathOf } from "./world.mjs";

const NAMES = ".names.json";

export class Library {
  constructor(root, names, fetchFile = null, build = "local") {
    this.root = root; this.build = build; this.fetchFile = fetchFile;
    this.paths = new Map(names.filter((name) => /\.\w+$/.test(name)).map((name) => [worldPathOf(name), name]));
    this.asked = 0;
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
    await each(missing, async (path) => keep(join(this.root, this.paths.get(path)), await this.fetchFile(this.paths.get(path), path)));
  }
}

function worldId(game, given, tokenFile) {
  if (given) return given;
  const list = join(dirname(tokenFile), "worlds.json");
  if (!existsSync(list)) throw new Error("no world id: give --world <id>, a world your token may read");
  const worlds = Object.entries(JSON.parse(readFileSync(list, "utf8")));
  let remote = "";
  try { remote = execFileSync("git", ["-C", game, "remote", "get-url", "origin"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }); } catch { remote = ""; }
  const at = remote.match(/\/(@[^/]+\/[^/]+?)(?:\.git)?\s*$/)?.[1], own = at && worlds.find(([name]) => name.endsWith(" " + at));
  const id = (own ?? worlds[0])?.[1];
  if (!id) throw new Error("no world id: give --world <id>, a world your token may read");
  return id;
}

export async function openLibrary({ game, cache, world, tokenFile = join(homedir(), ".spawn", "token"), refresh = false }) {
  const page = await ask(`${ORIGIN}/core/_/page`), build = JSON.parse(page.bytes.toString("utf8")).at;
  if (!/^[\w-]+$/.test(build)) throw new Error("the library's build has no name");
  const root = join(cache, build), list = join(root, NAMES);
  let door = null;
  const eject = async (name) => {
    door ??= { id: worldId(game, world, tokenFile), token: readFileSync(tokenFile, "utf8").trim() };
    const answer = await ask(`${ORIGIN}/api/sdk/v1/${encodeURIComponent(door.id)}/agent/verb/eject`, { method: "POST", headers: { authorization: `Bearer ${door.token}`, "content-type": "application/json" }, body: JSON.stringify({ args: [`library/${name}`] }) });
    if (answer.status === 401 || answer.status === 403) throw new Error(`the library door refused the token in ${tokenFile} (HTTP ${answer.status})`);
    try { return JSON.parse(answer.bytes.toString("utf8")); } catch { throw new Error(`library/${name}: the door answered HTTP ${answer.status} and no JSON`); }
  };
  if (refresh || !existsSync(list)) {
    const said = await eject("index"), names = [...new Set([...String(said.text).matchAll(/`library\/([^`\s]+)`/g)].map((m) => m[1]))].sort();
    if (names.length < 100) throw new Error("the library door named too few files");
    keep(list, JSON.stringify(names));
  }
  return new Library(root, JSON.parse(readFileSync(list, "utf8")), async (name, path) => {
    const file = (await eject(name)).files?.[0];
    if (!file) throw new Error(`library/${name}: the door handed out nothing`);
    if (file.path !== path) throw new Error(`library/${name}: the door puts it at ${file.path}, not ${path}`);
    return file.text.replace(/^\/\/ ejected from [^\n]*\n/, "");
  }, build);
}
