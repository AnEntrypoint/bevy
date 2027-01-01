import { siteUrl } from "./site.mjs";

const CONTROL_MS = 5000, CHUNK = 1 << 20, MARK = "spawn-pack/id";
const NEEDS_MORE_ROOM = 3, DONE = 1;
const nameOf = () => "spawn-code:" + siteUrl("");
const isHere = () => globalThis.navigator?.serviceWorker !== undefined && globalThis.caches !== undefined;

async function claims() {
  const workers = navigator.serviceWorker;
  const registration = await workers.register(siteUrl("spawn-sw.js"));
  await workers.ready;
  if (workers.controller) return;
  await new Promise((done) => {
    workers.addEventListener("controllerchange", done, { once: true });
    registration.active?.postMessage("claim");
  });
}

async function takesOver() {
  let late = null;
  const deadline = new Promise((_, fails) => { late = setTimeout(() => fails(new Error("no worker took the page over")), CONTROL_MS); });
  try { await Promise.race([claims(), deadline]); } finally { clearTimeout(late); }
}

function counted(stream, tells) {
  let seen = 0;
  return stream.pipeThrough(new TransformStream({ transform(chunk, controller) { seen += chunk.byteLength; tells(seen); controller.enqueue(chunk); } }));
}

const native = () => { try { return new DecompressionStream("brotli"); } catch { return null; } };

async function vendored() {
  const decoder = await import("../../vendor/brotli-dec/brotli_dec_wasm.js");
  await decoder.default({ module_or_path: new URL("../../vendor/brotli-dec/brotli_dec_wasm_bg.wasm", import.meta.url) });
  const inflate = new decoder.DecompressStream();
  let isFinished = false;
  return new TransformStream({
    transform(chunk, controller) {
      let input = chunk;
      for (;;) {
        const step = inflate.decompress(input, CHUNK), out = step.buf, code = step.code, used = step.input_offset;
        step.free();
        if (out.length) controller.enqueue(out);
        if (code === DONE) isFinished = true;
        if (code !== NEEDS_MORE_ROOM) return;
        input = input.subarray(used);
      }
    },
    flush() { if (!isFinished) throw new Error("the pack ended early"); },
  });
}

export function filesIn(bytes) {
  const length = new DataView(bytes.buffer, bytes.byteOffset).getUint32(0, true);
  let at = 4 + length;
  return JSON.parse(new TextDecoder().decode(bytes.subarray(4, at))).map(([path, size]) => ({ path, bytes: bytes.subarray(at, (at += size)) }));
}

const typeOf = (path) => (path.endsWith(".wasm") ? "application/wasm" : "text/javascript; charset=utf-8");

export async function unpacks(pack, tells, fetches = globalThis.fetch) {
  if (!isHere()) return false;
  const name = nameOf();
  try {
    await takesOver();
    let cache = await caches.open(name);
    const mark = await cache.match(siteUrl(MARK));
    if (mark && (await mark.text()) === pack.id) return true;
    await caches.delete(name);
    cache = await caches.open(name);
    for (const part of pack.parts) {
      const answer = await fetches(siteUrl(part.at));
      if (!answer.ok) throw new Error(part.at + ": the site answered " + answer.status);
      const opened = counted(answer.body, (seen) => tells(part.at, seen / part.packed)).pipeThrough(native() ?? (await vendored()));
      const bytes = new Uint8Array(await new Response(opened).arrayBuffer());
      for (const file of filesIn(bytes)) await cache.put(siteUrl(file.path), new Response(file.bytes, { headers: { "content-type": typeOf(file.path), "content-length": String(file.bytes.length) } }));
      tells(part.at, true);
    }
    await cache.put(siteUrl(MARK), new Response(pack.id));
    return true;
  } catch (error) {
    console.warn("the packed code is not used: " + (error?.message ?? error));
    await forgets();
    return false;
  }
}

export async function forgets() {
  if (isHere()) await caches.delete(nameOf()).catch(() => false);
}
