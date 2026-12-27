export const LEAST_S = 3, MOST_S = 30, KEPT = 8;
const RATE = 4e6, FRAMES = 30;
const TYPES = ["video/webm;codecs=vp8", "video/webm", "video/mp4"];

export const secondsOf = (after) => Math.min(MOST_S, Math.max(LEAST_S, Number(after) || 0));

export function makeMoments({ source, shelf, Recorder = globalThis.MediaRecorder, later = setTimeout }) {
  const list = [];
  let recording = false;
  const ready = shelf.read().then((kept) => { list.unshift(...kept.slice(-KEPT)); }, () => {});
  async function lay(moment) {
    await ready;
    list.push(moment);
    list.splice(0, list.length - KEPT);
    await shelf.write(list.slice()).catch(() => {});
  }
  function record(title, before, after) {
    const canvas = source();
    if (recording || typeof Recorder !== "function" || typeof canvas?.captureStream !== "function") return null;
    const type = TYPES.find((t) => Recorder.isTypeSupported?.(t)), parts = [];
    let stream, recorder;
    try {
      stream = canvas.captureStream(FRAMES);
      recorder = new Recorder(stream, { videoBitsPerSecond: RATE, ...(type ? { mimeType: type } : {}) });
    } catch { return null; }
    const release = () => { recording = false; for (const track of stream.getTracks()) track.stop(); };
    recorder.ondataavailable = (event) => { if (event.data.size > 0) parts.push(event.data); };
    recorder.onerror = release;
    recorder.onstop = () => {
      release();
      if (parts.length > 0) lay({ title: String(title ?? ""), clip: new Blob(parts, { type: recorder.mimeType || type || "video/webm" }) });
    };
    try { recorder.start(); } catch { release(); return null; }
    recording = true;
    later(() => { if (recorder.state !== "inactive") recorder.stop(); }, secondsOf(after) * 1000);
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
