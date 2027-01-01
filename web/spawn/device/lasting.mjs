import { site, siteUrl } from "./site.mjs";
import { bytesOf } from "./tally.mjs";

const HASHED = /^media\/([0-9a-f]{24})\.\w+$/, HALF = 12;
const words = (bytes, at, count) => String.fromCharCode(...bytes.subarray(at, at + count));
const numberAt = (bytes, at) => (bytes[at] | (bytes[at + 1] << 8) | (bytes[at + 2] << 16) | (bytes[at + 3] << 24)) >>> 0;
const WHOLE = {
  png: (bytes) => words(bytes, 1, 3) === "PNG" && words(bytes, bytes.length - 8, 4) === "IEND",
  webp: (bytes) => words(bytes, 0, 4) === "RIFF" && words(bytes, 8, 4) === "WEBP" && numberAt(bytes, 4) + 8 === bytes.length,
  jpg: (bytes) => bytes[0] === 0xff && bytes[1] === 0xd8 && bytes.at(-2) === 0xff && bytes.at(-1) === 0xd9,
  glb: (bytes) => words(bytes, 0, 4) === "glTF" && numberAt(bytes, 8) === bytes.length,
  json: (bytes) => /^\s*[[{]/.test(words(bytes, 0, 64)) && /[\]}]\s*$/.test(words(bytes, Math.max(0, bytes.length - 64), 64)),
};
WHOLE.jpeg = WHOLE.jpg;
const looksWhole = (path, bytes) => bytes.length > 0 && (WHOLE[/\w+$/.exec(path)[0]] ?? (() => !/^\s*<(!doctype|html)/i.test(words(bytes, 0, 64))))(bytes);

function pathOf(url) {
  const root = siteUrl(""), said = String(url).replace(/[?#].*$/, "");
  return said.startsWith(root) ? said.slice(root.length) : said;
}
export function hashIn(url) {
  const path = pathOf(url);
  return site.lasting === true && site.previews[path]?.at !== path ? HASHED.exec(path)?.[1] ?? null : null;
}
const plain = (url, how) => (how === undefined ? globalThis.fetch(url) : globalThis.fetch(url, how));

export async function asks(url, how, fetches = plain) {
  if (hashIn(url) === null) return fetches(url, how);
  const answer = await fetches(url, { ...how, cache: "force-cache" });
  if (answer.ok || answer.status === 416) return answer;
  await answer.body?.cancel();
  return fetches(url, { ...how, cache: "reload" });
}

async function isBroken(url, answer, bytes, isPart) {
  if (answer.status === 206) {
    const said = /(\d+)-(\d+)\//.exec(answer.headers.get("content-range") ?? "");
    return said !== null && bytes.length !== said[2] - said[1] + 1;
  }
  if (isPart || looksWhole(pathOf(url), bytes)) return false;
  const sum = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(sum.subarray(0, HALF), (byte) => byte.toString(16).padStart(2, "0")).join("") !== hashIn(url);
}
export async function brings(url, how) {
  const reads = async (answer) => ({ answer, bytes: answer.ok ? await bytesOf(url, answer) : null });
  const first = await reads(await asks(url, how));
  if (first.bytes === null || hashIn(url) === null || !(await isBroken(url, first.answer, first.bytes, how?.headers?.range !== undefined))) return first;
  return reads(await plain(url, { ...how, cache: "reload" }));
}
export async function bringsBlob(url) {
  const { answer, bytes } = await brings(url);
  return { answer, blob: bytes === null ? null : new Blob([bytes], { type: answer.headers.get("content-type") ?? "" }) };
}
