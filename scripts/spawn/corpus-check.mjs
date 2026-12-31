import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { convert, readArguments, ROOT } from "./convert.mjs";
import { generationOf } from "./generation.mjs";

const USAGE = "node scripts/spawn/corpus-check.mjs [<game dir>...] [--root <dir of game folders>] [--online]";
const FELL_BACK = /Converted with cached build \S+ instead/;
const where = (one) => (one.path ? `${one.path}:${one.line ?? 0} ` : "");

const UNFETCHED = /: not in the cache, and --offline forbids to fetch it$/;

export function faults({ gaps = [], missing = [], later = [] }, report = "") {
  const found = gaps.map((gap) => `${UNFETCHED.test(gap.what) ? "unfetched" : "gap"}: ${where(gap)}${gap.what.replace(UNFETCHED, "")}`);
  for (const one of missing) if (!one.mention) found.push(`missing: ${where(one)}${one.what}`);
  for (const one of later) found.push(`stand-in: ${where(one)}${one.names?.join(", ") ?? one.at}`);
  const older = report.split("\n").find((line) => FELL_BACK.test(line));
  if (older) found.push(`gap: ${older.replace(/^[-* ]+/, "")}`);
  return found;
}

export function isGame(dir) {
  try { return generationOf(dir) > 0; } catch { return false; }
}

export const gamesIn = (root) => readdirSync(root, { withFileTypes: true }).filter((entry) => entry.isDirectory() && !entry.name.startsWith(".")).map((entry) => join(root, entry.name)).filter(isGame).sort();

export async function checkOne(game, out, online = false, more = []) {
  rmSync(out, { recursive: true, force: true });
  const said = readArguments([game, out, "--without-engine", ...(online ? [] : ["--offline"]), ...more]);
  const result = await convert(resolve(game), resolve(out), said, () => {});
  const note = join(out, "CONVERSION.md");
  return faults(result, existsSync(note) ? readFileSync(note, "utf8") : "");
}

async function one(game, online) {
  try {
    const found = await checkOne(game, join(ROOT, "target/spawn-corpus", basename(game)), online);
    for (const line of found) console.log(line);
    process.exitCode = found.some((line) => !line.startsWith("unfetched:")) ? 2 : found.length ? 3 : 0;
  } catch (error) {
    console.log(`did not convert: ${error.message}`);
    process.exitCode = 1;
  }
}

function all(games, online) {
  if (!games.length) throw new Error(`no Spawn game found\n${USAGE}`);
  let failed = 0, unchecked = 0;
  for (const game of games) {
    const ran = spawnSync(process.execPath, ["--max-old-space-size=7000", fileURLToPath(import.meta.url), "--one", game, ...(online ? ["--online"] : [])], { encoding: "utf8", maxBuffer: 1 << 26 });
    const lines = ran.stdout.split("\n").filter(Boolean), unfetched = lines.filter((line) => line.startsWith("unfetched:")), shown = lines.filter((line) => !line.startsWith("unfetched:"));
    if (ran.status !== 0 && ran.status !== 3) { failed++; if (!lines.length) shown.push(`did not convert: ${ran.signal ?? ran.stderr.trim().split("\n").at(-1)}`); } else if (ran.status === 3) unchecked++;
    console.log(`${ran.status === 0 ? "ok" : ran.status === 3 ? "UNCHECKED" : "FAIL"} ${basename(game)}${shown.length ? ` (${shown.length})` : ""}${unfetched.length ? `, ${unfetched.length} assets not in the cache were not checked` : ""}`);
    for (const line of shown) console.log(`  ${line}`);
  }
  console.log(`${games.length - failed - unchecked} of ${games.length} games convert whole, ${failed} fail, ${unchecked} have assets that need --online to check`);
  process.exitCode = failed ? 2 : unchecked ? 3 : 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const words = process.argv.slice(2), take = (name) => { const at = words.indexOf(name); return at < 0 ? null : words.splice(at, 2)[1]; };
  const flag = (name) => { const at = words.indexOf(name); if (at >= 0) words.splice(at, 1); return at >= 0; };
  const online = flag("--online"), isOne = flag("--one"), root = take("--root");
  if (isOne) await one(words[0], online);
  else all(words.length ? words.map((word) => resolve(word)) : gamesIn(resolve(root ?? join(ROOT, ".."))), online);
}
