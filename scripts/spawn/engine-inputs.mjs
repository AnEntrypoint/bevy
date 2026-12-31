import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const INPUTS = ["crates/spawn", "wasm-spawn", "vendor", "scripts/build-spawn.sh", ":(exclude)wasm-spawn/Cargo.lock"];

export function engineInputs(root) {
  const names = execFileSync("git", ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", ...INPUTS], { maxBuffer: 1 << 28 }).toString().split("\0").filter(Boolean).sort();
  const sum = createHash("sha256");
  for (const name of names) if (existsSync(join(root, name))) sum.update(name + "\0").update(createHash("sha256").update(readFileSync(join(root, name))).digest());
  return sum.digest("hex");
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) process.stdout.write(engineInputs(fileURLToPath(new URL("../..", import.meta.url))) + "\n");
