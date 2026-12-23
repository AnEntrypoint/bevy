import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { ask, keep } from "./net.mjs";
import { listFiles } from "./world.mjs";

const RELEASE = "https://github.com/AnEntrypoint/bevy/releases/download/spawn-engine/spawn-engine.tar.gz";
const NEEDS = ["spawn.js", "spawn_bg.wasm"];
const whole = (dir) => NEEDS.every((name) => existsSync(join(dir, name)));

export async function openEngine({ given, root, cache }) {
  if (given) { if (!whole(given)) throw new Error(`--engine ${given}: ${NEEDS.join(" and ")} are not both there`); return read(given); }
  const own = join(root, "web/spawn/engine");
  if (whole(own)) return read(own);
  const dir = join(cache, "engine"), tag = join(cache, "engine.tag"), was = existsSync(tag) ? readFileSync(tag, "utf8") : "";
  let answer;
  try { answer = await ask(RELEASE, whole(dir) && was ? { headers: { "if-none-match": was } } : {}, { ms: 300000, tries: 3 }); } catch (error) { if (whole(dir)) return read(dir); throw new Error(`no engine: web/spawn/engine is empty and the release did not answer (${error.message})`); }
  if (answer.status === 304) return read(dir);
  if (answer.status !== 200) { if (whole(dir)) return read(dir); throw new Error(`no engine: build it into web/spawn/engine (scripts/build-spawn.sh), give --engine <dir>, or publish the release spawn-engine (HTTP ${answer.status})`); }
  const pack = join(cache, "engine.tar.gz"), fresh = join(cache, "engine.new");
  keep(pack, answer.bytes);
  rmSync(fresh, { recursive: true, force: true });
  mkdirSync(fresh, { recursive: true });
  execFileSync("tar", ["-xzf", pack, "-C", fresh, "--no-same-owner"]);
  if (!whole(fresh)) throw new Error("the release spawn-engine lacks " + NEEDS.join(" or "));
  rmSync(dir, { recursive: true, force: true });
  renameSync(fresh, dir);
  keep(tag, answer.headers.get("etag") ?? "");
  return read(dir);
}
const read = (dir) => new Map(listFiles(dir).map((name) => [`spawn/engine/${name}`, readFileSync(join(dir, name))]));
