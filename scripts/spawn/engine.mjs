import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { engineInputs } from "./engine-inputs.mjs";
import { ask, keep } from "./net.mjs";
import { listFiles } from "./world.mjs";

const RELEASE = "https://github.com/AnEntrypoint/bevy/releases/download/spawn-engine/spawn-engine.tar.gz";
const NEEDS = ["spawn.js", "spawn_bg.wasm"];
const STAMP = "engine.inputs";
const whole = (dir) => NEEDS.every((name) => existsSync(join(dir, name)));
export const builtFrom = (dir, inputs) => whole(dir) && existsSync(join(dir, STAMP)) && readFileSync(join(dir, STAMP), "utf8").trim() === inputs;

export async function openEngine({ given, root, cache }) {
  if (given) { if (!whole(given)) throw new Error(`--engine ${given}: ${NEEDS.join(" and ")} are not both there`); return read(given); }
  const own = join(root, "web/spawn/engine"), inputs = engineInputs(root);
  if (builtFrom(own, inputs)) return read(own);
  const released = await openRelease(cache);
  if (builtFrom(released, inputs)) return read(released);
  throw new Error(`no engine of this checkout: ${whole(own) ? "web/spawn/engine was built from other sources" : "web/spawn/engine is empty"} and so was the release spawn-engine. Run scripts/build-spawn.sh, or push and let the spawn workflow publish it, or give --engine <dir>`);
}

async function openRelease(cache) {
  const dir = join(cache, "engine"), tag = join(cache, "engine.tag"), was = existsSync(tag) ? readFileSync(tag, "utf8") : "";
  let answer;
  try { answer = await ask(RELEASE, whole(dir) && was ? { headers: { "if-none-match": was } } : {}, { tries: 3 }); } catch (error) { if (whole(dir)) return dir; throw new Error(`no engine: the release did not answer (${error.message})`); }
  if (answer.status === 304) return dir;
  if (answer.status !== 200) { if (whole(dir)) return dir; throw new Error(`no engine: build it into web/spawn/engine (scripts/build-spawn.sh), give --engine <dir>, or publish the release spawn-engine (HTTP ${answer.status})`); }
  const pack = join(cache, "engine.tar.gz"), fresh = join(cache, "engine.new");
  keep(pack, answer.bytes);
  rmSync(fresh, { recursive: true, force: true });
  mkdirSync(fresh, { recursive: true });
  execFileSync("tar", ["-xzf", pack, "-C", fresh, "--no-same-owner"]);
  if (!whole(fresh)) throw new Error("the release spawn-engine lacks " + NEEDS.join(" or "));
  rmSync(dir, { recursive: true, force: true });
  renameSync(fresh, dir);
  keep(tag, answer.headers.get("etag") ?? "");
  return dir;
}
const read = (dir) => new Map(listFiles(dir).map((name) => [`spawn/engine/${name}`, readFileSync(join(dir, name))]));
