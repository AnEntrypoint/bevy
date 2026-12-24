import { loading } from "../device/shell.mjs";

const KEY = "spawn-graphics-lost-at", GAP_MS = 60000;
let isWatched = false;
export const hasLost = (page = globalThis) => { try { return page.sessionStorage.getItem(KEY) !== null; } catch { return false; } };

export function onLoss({ reason, message }, page = globalThis) {
  if (reason === "destroyed") return "ended";
  let before = 0, isKept = false;
  try { before = Number(page.sessionStorage.getItem(KEY)) || 0; page.sessionStorage.setItem(KEY, String(Date.now())); isKept = true; } catch { before = 0; }
  console.error("the graphics device was lost: " + (message || reason || "no reason given"));
  if (isKept && Date.now() - before > GAP_MS) { page.location.reload(); return "reloaded"; }
  loading.fail("The graphics of this device stopped: close other pages that draw much."); return "told";
}

export function watchLoss(hears = () => {}, Adapter = globalThis.GPUAdapter) {
  if (isWatched || !Adapter?.prototype?.requestDevice) return; isWatched = true;
  const ask = Adapter.prototype.requestDevice;
  Adapter.prototype.requestDevice = async function (...wanted) { const device = await ask.apply(this, wanted); device.lost.then((loss) => onLoss(loss)); device.addEventListener?.("uncapturederror", (event) => hears(event.error)); return device; };
}
