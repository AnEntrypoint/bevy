import { replaceableTs } from '../vendor/wireweave/src/dtag.js';

const SLOTS = 8;
const RESUME_WAIT_MS = 3000;
const ROOMS_KEPT = 64;
const STAMP_STEPS_MAX = 3600;
const INDEX = 'wireweave-seats';
const FIELDS = ['zn_sk', 'zn_pk', 'stamp'];

const storageOf = (name) => {
  try {
    return window[name];
  } catch {
    return null;
  }
};

const under = (storage, prefix) => ({
  getItem: (key) => storage.getItem(prefix + key),
  setItem: (key, value) => storage.setItem(prefix + key, value),
  removeItem: (key) => storage.removeItem(prefix + key),
});

const holdLock = (name, options) => new Promise((resolve) => {
  navigator.locks.request(name, options, (lock) => {
    resolve(lock !== null);
    return lock === null ? undefined : new Promise(() => {});
  }).catch(() => resolve(false));
});

async function claimSlot(seat, tab) {
  const kept = Number.parseInt(tab?.getItem(seat) ?? '', 10);
  if (kept >= 0 && kept < SLOTS && await holdLock(`${seat}:${kept}`, { signal: AbortSignal.timeout(RESUME_WAIT_MS) })) return kept;
  for (let slot = 0; slot < SLOTS; slot += 1) {
    if (await holdLock(`${seat}:${slot}`, { ifAvailable: true })) return slot;
  }
  return null;
}

function rememberRoom(storage, prefix) {
  let known = [];
  try {
    known = JSON.parse(storage.getItem(INDEX) ?? '[]');
  } catch {
    known = [];
  }
  const rooms = (Array.isArray(known) ? known : []).filter((entry) => typeof entry === 'string' && entry !== prefix);
  rooms.push(prefix);
  for (const old of rooms.splice(0, Math.max(0, rooms.length - ROOMS_KEPT))) {
    for (const field of FIELDS) storage.removeItem(old + field);
  }
  storage.setItem(INDEX, JSON.stringify(rooms));
}

export async function claimKey(auth, seat) {
  const tab = storageOf('sessionStorage');
  const shared = storageOf('localStorage');
  try {
    let storage = shared;
    let prefix = '';
    if (navigator.locks && shared) {
      const slot = await claimSlot(seat, tab);
      if (slot === null) return { returning: false, leave: () => {} };
      tab?.setItem(seat, String(slot));
      prefix = `${seat}:${slot}:`;
      rememberRoom(shared, prefix);
    } else if (tab) {
      storage = tab;
      prefix = `${seat}:tab:`;
    } else {
      return { returning: false, leave: () => {} };
    }
    const own = under(storage, prefix);
    auth.storage = own;
    const returning = auth.loadFromStorage();
    if (!returning) auth.generateKey();
    const stamp = Number(own.getItem('stamp') ?? 0);
    for (let step = 0; returning && step < STAMP_STEPS_MAX && replaceableTs() < stamp; step += 1);
    return {
      returning,
      leave: () => {
        try {
          own.setItem('stamp', String(replaceableTs() + 2));
        } catch {
          auth.dispatchEvent(new CustomEvent('storage-error', { detail: { key: 'stamp' } }));
        }
      },
    };
  } catch (error) {
    auth.dispatchEvent(new CustomEvent('storage-error', { detail: { key: seat, message: String(error) } }));
    if (!auth.isLoggedIn()) auth.generateKey();
    return { returning: false, leave: () => {} };
  }
}
