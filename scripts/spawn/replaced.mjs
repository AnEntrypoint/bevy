import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

export function readReplaced(root) {
  const list = join(root, "web/spawn/lib/replaced.json"), out = new Map();
  if (!existsSync(list)) return out;
  const pathOf = (key) => (key.split("/").length > 2 ? key.replace(/^lib\//, "") : key);
  for (const [key, r] of Object.entries(JSON.parse(readFileSync(list, "utf8")))) {
    const path = pathOf(key), file = join(root, r.file);
    if (!existsSync(file)) throw new Error(`web/spawn/lib/replaced.json: ${key} names ${r.file}, which is not there`);
    out.set(path, { file, adds: !!r.adds });
    if (r.keeps) out.set(pathOf(r.keeps), { library: path });
  }
  return out;
}
