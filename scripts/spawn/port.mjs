import { execFileSync, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { homedir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const USAGE = "node scripts/spawn/port.mjs <spawn game address or folder> [github owner/repository]";
const ROOT = fileURLToPath(new URL("../..", import.meta.url));
const KEPT = new Set([".git", "PARITY.md", "parity"]);
const SECRET = /\b(sak|sbk)_[0-9a-f]{16,}|\bgh[pousr]_[A-Za-z0-9]{30,}|\bgithub_pat_[A-Za-z0-9_]{40,}|-----BEGIN [A-Z ]*PRIVATE KEY-----/;
const PRIVATE_NAME = /^(AGENTS|CLAUDE)\.md$|^\.env|^\.spawn$|^\.gm$/i;
const RUN_WITHIN_MS = 3600000, SERVED_WITHIN_MS = 600000;

export function sourceOf(given) {
  const address = given.match(/^https?:\/\/(?:www\.)?spawn\.co\/(@[\w-]+)\/([\w-]+)(?:@[\w-]+)?\/?$/);
  if (!address) return { folder: resolve(given), name: basename(resolve(given)) };
  return { clone: `https://git.spawn.co/${address[1]}/${address[2]}.git`, name: address[2], owner: address[1].slice(1) };
}

const run = (file, args, options = {}) => execFileSync(file, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 26, ...options });
const stop = (line, code = 2) => Object.assign(new Error(line), { code });
const filesUnder = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.name === ".git" ? [] : entry.isDirectory() ? [join(dir, entry.name), ...filesUnder(join(dir, entry.name))] : [join(dir, entry.name)]));

export function unpublishable(dir, held = []) {
  const found = [];
  for (const path of filesUnder(dir)) {
    if (PRIVATE_NAME.test(basename(path))) found.push(path + ": a private file");
    if (!statSync(path).isFile()) continue;
    const text = readFileSync(path).toString("latin1");
    if (SECRET.test(text) || held.some((secret) => text.includes(secret))) found.push(path + ": holds a secret");
  }
  return found;
}

function tokens() {
  const file = process.env.SPAWN_TOKEN_FILE ?? join(homedir(), ".spawn", "token");
  return existsSync(file) ? readFileSync(file, "utf8").split(/\s+/).filter((word) => word.length >= 20) : [];
}

function fetched({ folder, clone, owner, name }) {
  if (folder) return folder;
  const at = join(ROOT, "target/spawn-games", owner + "-" + name);
  if (existsSync(join(at, ".git"))) run("git", ["-C", at, "pull", "--ff-only", "-q"]);
  else run("git", ["clone", "-q", clone, at]);
  return at;
}

function convertTo(game, out, media) {
  rmSync(out, { recursive: true, force: true });
  const ran = spawnSync(process.execPath, [join(ROOT, "scripts/spawn/convert.mjs"), game, out, "--media=" + media, ...(process.env.SPAWN_RATE ? ["--rate", process.env.SPAWN_RATE] : [])], { stdio: "inherit" });
  if (ran.status !== 0) throw stop("the game was not converted whole, so nothing was published", ran.status || 1);
}

function publish(site, repo, checkout) {
  const exists = spawnSync("gh", ["repo", "view", repo], { stdio: "ignore" }).status === 0;
  if (!exists) run("gh", ["repo", "create", repo, "--public"]);
  rmSync(checkout, { recursive: true, force: true });
  run("gh", ["repo", "clone", repo, checkout]);
  for (const name of readdirSync(checkout)) if (!KEPT.has(name)) rmSync(join(checkout, name), { recursive: true, force: true });
  cpSync(site, checkout, { recursive: true });
  run("git", ["-C", checkout, "add", "-A"]);
  if (spawnSync("git", ["-C", checkout, "diff", "--cached", "--quiet"]).status !== 0) run("git", ["-C", checkout, "commit", "-qm", "The game as converted from Spawn"]);
  run("git", ["-C", checkout, "branch", "-M", "main"]);
  run("git", ["-C", checkout, "push", "-q", "-u", "origin", "main"]);
  spawnSync("gh", ["api", `repos/${repo}/pages`, "-X", "POST", "-f", "build_type=workflow"], { stdio: "ignore" });
  return run("git", ["-C", checkout, "rev-parse", "HEAD"]).trim();
}

const rest = (ms) => new Promise((done) => setTimeout(done, ms));

async function served(repo, commit, checkout) {
  const begun = Date.now();
  let started = false;
  for (;;) {
    const [last] = JSON.parse(run("gh", ["run", "list", "-R", repo, "--commit", commit, "--json", "status,conclusion,url", "-L", "1"]) || "[]");
    if (last?.status === "completed") {
      if (last.conclusion !== "success") throw stop("publishing failed: " + last.url);
      break;
    }
    if (!last && !started && Date.now() - begun > 60000) { started = true; spawnSync("gh", ["workflow", "run", "pages.yml", "-R", repo], { stdio: "ignore" }); }
    if (Date.now() - begun > RUN_WITHIN_MS) throw stop("publishing of " + repo + " did not end");
    await rest(20000);
  }
  const [owner, name] = repo.split("/"), address = `https://${owner.toLowerCase()}.github.io/${name}/`;
  const wanted = readFileSync(join(checkout, "spawn-files.json"), "utf8");
  for (const until = Date.now() + SERVED_WITHIN_MS; Date.now() < until; await rest(15000)) {
    const answer = await fetch(address + "spawn-files.json?" + Date.now()).catch(() => null);
    if (answer?.ok && (await answer.text()) === wanted) return address;
  }
  throw stop(address + " does not serve the commit that was published");
}

export async function port(given, repo, say = console.error) {
  const source = sourceOf(given), work = join(ROOT, "target/spawn-port", source.name), out = join(work, "site");
  const game = fetched(source);
  mkdirSync(work, { recursive: true });
  convertTo(game, out, "all");
  const { drawnCheck } = createRequire(import.meta.url)("./drawn-check.cjs");
  const local = await drawnCheck(out, join(work, "drawn-local"), { say });
  if (!repo || local.code !== 0) return { address: out, ...local };
  const slim = join(work, "slim"), site = join(work, "published");
  convertTo(game, slim, "remote");
  const found = unpublishable(slim, tokens());
  if (found.length) throw stop("not published:\n" + found.join("\n"));
  const commit = publish(slim, repo, site);
  say("pushed " + commit + " to " + repo);
  const address = await served(repo, commit, site);
  const drawn = await drawnCheck(address, join(work, "drawn"), { say });
  return { address, ...drawn };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [given, repo, more] = process.argv.slice(2);
  if (!given || more || (repo && !/^[\w-]+\/[\w.-]+$/.test(repo))) { console.error(USAGE); process.exit(1); }
  try {
    const { address, code, lines } = await port(given, repo);
    for (const line of lines) console.log(line);
    console.log((code === 0 ? "PORTED " : code === 3 ? "NOT CHECKED " : "FAILED ") + address);
    process.exitCode = code;
  } catch (error) {
    console.log("FAILED: " + error.message);
    process.exitCode = error.code > 0 ? error.code : 1;
  }
}
