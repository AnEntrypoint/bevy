import { storage } from '../../spawn/device/store.mjs';

const EVERY = 1000, SMALL = 1 << 20;
export function makeKept({ id, seat = () => 0, tell, local = globalThis.localStorage, large = storage, later = setTimeout, stop = clearTimeout, now = () => Date.now() }) {
  const slotOf = () => { const at = seat(); return at === null ? null : `spawn6:${id}:player${at === 0 ? '' : ':' + at}`; };
  let state, timer = 0, said = null, lastAt = -1e9;
  function flush() {
    stop(timer);
    timer = 0;
    if (state === undefined) return;
    let text;
    try { text = JSON.stringify({ state }); } catch (error) { tell(error); state = undefined; return; }
    state = undefined;
    lastAt = now();
    const slot = slotOf();
    if (text === said || slot === null) return;
    said = text;
    try { if (text.length > SMALL) throw new Error('large'); local.setItem(slot, text); } catch {
      large.write(slot, text).then(() => { try { local.removeItem(slot); } catch {} }, tell);
    }
  }
  return {
    async read() {
      let text = null;
      const slot = slotOf();
      if (slot === null) return null;
      try { text = local.getItem(slot); } catch {}
      if (text === null) { const bytes = await large.read(slot).catch(() => undefined); if (bytes !== undefined) text = new TextDecoder().decode(bytes); }
      if (text === null) return null;
      try { const kept = JSON.parse(text); return kept !== null && typeof kept === 'object' && kept.state !== undefined ? kept : null; } catch { return null; }
    },
    write(next) {
      state = next;
      if (timer === 0) timer = later(flush, Math.max(0, EVERY - (now() - lastAt)));
    },
    flush,
  };
}
