const MOST = 200, MISSING_AFTER_MS = 1000, SHOWN_MS = 8000;
const FRAME = /game\/world\/([^\s()?#:]+)(?:\?[^\s():]*)?:(\d+)/g;
const told = new Set();
export const faults = [];

export function placeIn(stack, where = "") {
  if (/:\d+$/.test(where)) return where;
  const frames = [...String(stack ?? "").matchAll(FRAME)];
  if (where === "") return frames.length === 0 ? "" : frames[0][1] + ":" + frames[0][2];
  const own = frames.find(([, file]) => where.startsWith(file) && !/[\w./-]/.test(where[file.length] ?? ""));
  return own === undefined ? where : own[1] + ":" + own[2] + where.slice(own[1].length);
}

export const reasonOf = (error, where = "") => [placeIn(error?.stack, where), String(error?.message ?? error)].filter((part) => part !== "").join(": ").slice(0, 400);

export const lacking = [];
export const missingNote = () => (lacking.length === 0 ? "" : "Part of this game is missing (" + lacking.length + "): " + lacking[0]);
let hides = null;
export function lacks(error, where = "") {
  const said = reasonOf(error, where), page = globalThis.document;
  if (lacking.includes(said) || lacking.length > MOST) return;
  lacking.push(said);
  if (!page?.body) return;
  let note = page.getElementById("spawn-missing");
  if (note === null) {
    note = page.body.appendChild(page.createElement("p"));
    note.id = "spawn-missing";
    note.setAttribute("role", "alert");
  }
  note.textContent = missingNote();
  note.hidden = false;
  clearTimeout(hides);
  hides = setTimeout(() => { note.hidden = true; }, SHOWN_MS);
  hides?.unref?.();
}

export function fault(error, where = "") {
  const message = String(error?.message ?? error), from = placeIn(error?.stack, String(where)), said = from === "" ? message : from + ": " + message;
  if (told.has(said) || faults.length > MOST) return;
  told.add(said);
  const isLast = faults.length === MOST, line = isLast ? "more than " + MOST + " different faults: the rest are not told" : said;
  faults.push(line);
  if (error instanceof Error && !isLast) console.error(line, error); else console.error(line);
}

export function faultOf(event) {
  if (!event.error && String(event.message).startsWith("ResizeObserver loop")) return;
  fault(event.error ?? event.message, event.error?.stack?.includes("game/world/") ? "" : placeIn(event.filename + ":" + event.lineno));
}

const LOOKS_EVERY_MS = 2000;

export function stillPlain(drawing) {
  if (!drawing) return "";
  if (drawing.standIns === 0) return "";
  return "Still building: " + drawing.standIns + (drawing.standIns === 1 ? " part is" : " parts are") + " drawn plain for now";
}

export function tellDrawing(page, drawing) {
  for (const where of drawing?.lost ?? []) lacks(new Error("never drawn: " + where));
  const said = stillPlain(drawing);
  let note = page.getElementById("spawn-plain");
  if (note === null) {
    if (said === "") return;
    note = page.body.appendChild(page.createElement("p"));
    note.id = "spawn-plain";
    note.setAttribute("role", "status");
  }
  note.textContent = said;
  note.hidden = said === "";
}

if (globalThis.document) setInterval(() => { if (document.body) tellDrawing(document, globalThis.__spawnDrawing?.()); }, LOOKS_EVERY_MS)?.unref?.();

const missed = new Set();
export const asker = () => new Error("asked here");
export function missing(path, asked = null, said = "the site has no such file") {
  if (missed.has(path)) return;
  missed.add(path);
  setTimeout(() => {
    if (faults.some((line) => line.includes(path))) return;
    const error = new Error(path + ": " + said);
    if (asked?.stack) error.stack = asked.stack.replace(/^.*asked here/, () => "Error: " + error.message);
    fault(error);
    lacks(error);
  }, MISSING_AFTER_MS);
}
