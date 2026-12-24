import { desk, tell } from "./desk.mjs";
import { loading } from "../device/shell.mjs";

const QUIET_MS = 1500, HEAL_MS = 10000, FORGET_MS = 60000, MOST = 4, REMAKE_FRAMES = 6, FRESH_FRAMES = 16;
export const shorts = { count: 0, at: -Infinity, isDue: false, remakeAt: 0, since: 0 };
const isShort = (error) => /OutOfMemory/.test(error?.constructor?.name ?? "") || /out.of.(device.|host.)?memory/i.test(error?.message ?? "");
const isBroken = (error) => /invalid due to a previous error|\[Invalid /i.test(error?.message ?? "");

export function hearsShort(error, now = performance.now()) {
  const first = isShort(error); if (!first && !(isBroken(error) && shorts.count > 0 && now - shorts.at > HEAL_MS && now - shorts.at < FORGET_MS)) return false;
  if (now - shorts.at < QUIET_MS) return true;
  shorts.count = now - shorts.at > FORGET_MS ? 1 : shorts.count + 1; shorts.at = now; shorts.isDue = true; return true;
}

export function settleShort({ relieve, remake, detail, press }) {
  if (shorts.remakeAt > 0 && desk.frame >= shorts.remakeAt) { shorts.remakeAt = 0; remake(shorts.since); }
  if (!shorts.isDue) return true; shorts.isDue = false; if (press()) shorts.count = 1;
  if (shorts.count > MOST) { console.error("the graphics memory ran out " + shorts.count + " times: the picture stops"); loading.fail("This device has too little graphics memory for this game: close other pages that draw much."); desk.ready = false; return false; }
  tell(new Error("the graphics memory ran out: the picture goes on with less detail"), "the picture");
  shorts.since = desk.frame - FRESH_FRAMES; detail(); relieve(); shorts.remakeAt = desk.frame + REMAKE_FRAMES; return true;
}
