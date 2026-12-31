const root = new URL("../../", import.meta.url);
const inWorker = typeof WorkerGlobalScope !== "undefined" && globalThis instanceof WorkerGlobalScope;
const none = { id: "game", name: "", description: "", settings: {}, media: {}, previews: {}, lasting: false };
function handed() {
  if (!inWorker || typeof globalThis.name !== "string" || !globalThis.name.startsWith('{"spawn":')) return none;
  return { ...none, ...JSON.parse(globalThis.name).spawn };
}
export let site = handed();
export const setSite = (said) => { site = { ...none, ...said, previews: said.previews ?? {} }; };
export const workerName = () => JSON.stringify({ spawn: { id: site.id, media: site.media, previews: site.previews, lasting: site.lasting } });

const absolute = /^[a-z][a-z0-9+.-]*:|^\/\//i;
const tidy = (path) => path.replace(/^(\.?\/)+/, "");
export const siteUrl = (path) => new URL(path, root).href;
let storedOf = null, storedIn = null;
const isStored = (path) => {
  if (storedOf !== site) { storedOf = site; storedIn = new Set([...Object.values(site.media), ...Object.keys(site.previews), ...Object.values(site.previews).flatMap((p) => p.at ?? [])]); }
  return storedIn.has(path);
};
export function placeOf(path) {
  path = String(path);
  if (absolute.test(path)) return { url: path, name: path, query: "" };
  const said = tidy(path), at = said.search(/[?#]/), name = site.media[said] !== undefined || at < 0 ? said : said.slice(0, at);
  const query = name === said ? "" : /\?([^#]*)/.exec(said)?.[1] ?? "", stored = site.media[name];
  if (stored !== undefined) return { url: siteUrl(stored), name, query };
  if (isStored(name)) return { url: siteUrl(name), name, query };
  return { url: siteUrl("game/world/" + name.split("/").map(encodeURIComponent).join("/")), name, query, missing: name.startsWith("cdn/") };
}
export const mediaUrl = (path) => placeOf(path).url;
let isHeld = false;
export const holdsPreviews = (to) => { isHeld = to; };
export function previewOf(path) {
  if (isHeld || String(path).includes("?")) return null;
  const { name } = placeOf(path), is = site.previews[site.media[name] ?? name];
  return is === undefined || is.at === undefined ? null : { path: is.at, wide: is.wide, high: is.high, ...(is.cells ? { cells: true } : {}), ...(is.bytes ? { bytes: is.bytes } : {}) };
}
export const isLate = (path) => { if (isHeld) return false; const { name } = placeOf(path); return site.previews[site.media[name] ?? name]?.late === true; };
export const inSite = (path) => site.media[placeOf(path).name] !== undefined;
export function codeUrl(path) {
  path = String(path);
  return absolute.test(path) ? path : siteUrl("game/world/" + tidy(path));
}
