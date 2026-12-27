import { loading } from "../device/shell.mjs";
import { ceils } from "./ceiling.mjs";

const KEY = "spawn-graphics-lost-at";
let isWatched = false;
export const hasLost = (page = globalThis) => { try { return page.sessionStorage.getItem(KEY) !== null; } catch { return false; } };

export function onLoss({ reason, message }, page = globalThis) {
  if (reason === "destroyed") return "ended";
  try { page.sessionStorage.setItem(KEY, String(Date.now())); } catch {}
  console.error("the graphics device was lost: " + (message || reason || "no reason given"));
  loading.fail("The graphics of this device stopped.", "If other pages stopped too, close every window of the browser and open it again. Else close pages that draw much, then try again."); return "told";
}

export function watchLoss(hears = () => {}, Adapter = globalThis.GPUAdapter) {
  if (isWatched || !Adapter?.prototype?.requestDevice) return; isWatched = true;
  const ask = Adapter.prototype.requestDevice;
  Adapter.prototype.requestDevice = async function (...wanted) { const device = await ask.apply(this, wanted); ceils(device); device.lost.then((loss) => onLoss(loss)); device.addEventListener?.("uncapturederror", (event) => hears(event.error)); return device; };
}
