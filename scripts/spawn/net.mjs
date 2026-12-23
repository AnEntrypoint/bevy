import { createHash } from "node:crypto";
import { mkdirSync, renameSync, writeFileSync } from "node:fs";
import net from "node:net";
import { dirname } from "node:path";

net.setDefaultAutoSelectFamilyAttemptTimeout?.(5000);

export const ORIGIN = "https://www.spawn.co";
export const AT_ONCE = 4;
export const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const rest = (ms) => new Promise((ok) => setTimeout(ok, ms));

export function keep(path, bytes) {
  mkdirSync(dirname(path), { recursive: true });
  const part = `${path}.${process.pid}.part`;
  writeFileSync(part, bytes);
  renameSync(part, path);
}

export async function ask(url, options = {}, { tries = 6, ms = 60000 } = {}) {
  let last;
  for (let k = 0; k < tries; k++) {
    try {
      const answer = await fetch(url, { ...options, signal: AbortSignal.timeout(ms) }), bytes = Buffer.from(await answer.arrayBuffer());
      if (answer.status !== 429 && answer.status < 500) return { status: answer.status, bytes, headers: answer.headers };
      last = new Error(`${new URL(url).pathname}: HTTP ${answer.status}`);
      const after = Number(answer.headers.get("retry-after"));
      await rest(after > 0 ? Math.min(after, 120) * 1000 : answer.status === 429 ? 10000 * (k + 1) : 1500 * (k + 1));
    } catch (error) {
      last = new Error(`${new URL(url).pathname}: ${error.cause?.code ?? error.name ?? "failed"}`);
      await rest(1500 * (k + 1));
    }
  }
  throw last;
}

export async function each(list, fn, atOnce = AT_ONCE) {
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(atOnce, list.length) }, async () => { while (next < list.length) { const i = next++; await fn(list[i], i); } }));
}
