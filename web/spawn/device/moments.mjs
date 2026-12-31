export const LEAST_S = 3, MOST_S = 30, KEPT = 8;
const RATE = 4e6, FRAMES = 30, LIVE_MOST = 2;
const TYPES = ["video/webm;codecs=vp8", "video/webm", "video/mp4"];

export const secondsOf = (after) => Math.min(MOST_S, Math.max(LEAST_S, Number(after) || 0));
export const beforeOf = (before, after) => Math.min(MOST_S - secondsOf(after), Math.max(0, Number(before) || 0));

export function makeMoments({ source, shelf, Recorder = globalThis.MediaRecorder, later = setTimeout, cancel = clearTimeout, now = () => performance.now() }) {
  const list = [], rolls = [];
  let taking = null, stream = null, span = 0, turning = null;
  const ready = shelf.read().then((kept) => { list.unshift(...kept.slice(-KEPT)); }, () => {});
  async function lay(moment) {
    await ready;
    list.push(moment);
    list.splice(0, list.length - KEPT);
    await shelf.write(list.slice()).catch(() => {});
  }
  function release() {
    if (taking !== null || rolls.length !== 0 || stream === null) return;
    for (const track of stream.getTracks()) track.stop();
    stream = null;
  }
  function leaves(roll) {
    if (taking === roll) taking = null;
    const at = rolls.indexOf(roll);
    if (at >= 0) rolls.splice(at, 1);
    release();
  }
  function begins() {
    const canvas = source();
    if (typeof Recorder !== "function" || typeof canvas?.captureStream !== "function") return null;
    const type = TYPES.find((t) => Recorder.isTypeSupported?.(t)), roll = { parts: [], title: null, at: now() };
    try {
      stream ??= canvas.captureStream(FRAMES);
      roll.recorder = new Recorder(stream, { videoBitsPerSecond: RATE, ...(type ? { mimeType: type } : {}) });
      const { recorder, parts } = roll;
      recorder.ondataavailable = (event) => { if (event.data.size > 0) parts.push(event.data); };
      recorder.onerror = () => leaves(roll);
      recorder.onstop = () => {
        leaves(roll);
        if (roll.title !== null && parts.length > 0) lay({ title: roll.title, clip: new Blob(parts, { type: recorder.mimeType || type || "video/webm" }) });
      };
      recorder.start();
    } catch { release(); return null; }
    return roll;
  }
  const stops = (roll) => { if (roll.recorder.state !== "inactive") roll.recorder.stop(); };
  function rollsOne() {
    const roll = begins();
    if (roll !== null) rolls.push(roll);
  }
  function turns() {
    turning = later(turns, span * 1000);
    if (taking !== null) { if (rolls.length === 0) rollsOne(); return; }
    while (rolls.length >= LIVE_MOST) stops(rolls.shift());
    rollsOne();
  }
  function widens(before) {
    if (before <= span) return;
    span = before;
    if (turning !== null) cancel(turning);
    if (rolls.length === 0) turns(); else turning = later(turns, span * 1000);
  }
  const reaching = (before) => rolls.findLast((roll) => now() - roll.at >= before * 1000) ?? rolls[0];
  function record(title, before, after) {
    if (taking !== null) return null;
    const back = beforeOf(before, after), had = back > 0 ? reaching(back) : undefined, roll = had ?? begins();
    if (roll === null) return null;
    if (had !== undefined) rolls.splice(rolls.indexOf(had), 1);
    roll.title = String(title ?? "");
    taking = roll;
    later(() => stops(roll), secondsOf(after) * 1000);
    widens(back);
    return null;
  }
  return { record, ready, list: () => list.slice(), find: (title) => list.findLast((m) => m.title === title) };
}

export function shelfOf(name, factory = globalThis.indexedDB) {
  const deal = (mode, act) => new Promise((resolve, reject) => {
    if (factory === undefined) return reject(new Error("no database"));
    const ask = factory.open(name(), 1);
    ask.onupgradeneeded = () => ask.result.createObjectStore("moments");
    ask.onerror = ask.onblocked = () => reject(ask.error);
    ask.onsuccess = () => {
      const base = ask.result, work = base.transaction("moments", mode), done = act(work.objectStore("moments"));
      work.oncomplete = () => { base.close(); resolve(done.result); };
      work.onerror = work.onabort = () => { base.close(); reject(work.error); };
    };
  });
  return { read: () => deal("readonly", (s) => s.get("kept")).then((kept) => kept ?? []), write: (list) => deal("readwrite", (s) => s.put(list, "kept")) };
}
