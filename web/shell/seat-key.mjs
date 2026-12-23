import { replaceableTs } from '../vendor/wireweave/src/dtag.js';

const SLOTS = 8;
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

const holdLock = (locks, name, options) => new Promise((resolve) => {
  locks.request(name, options, (lock) => {
    resolve(lock !== null);
    return lock === null ? undefined : new Promise(() => {});
  }).catch(() => resolve(false));
});

const lockOf = (seat, slot) => `${seat}:${slot}`;

async function resumeSlot(seat, slot, { locks, openChannel }) {
  const channel = openChannel(seat);
  const taken = new AbortController();
  channel.addEventListener('message', ({ data }) => {
    if (data.taken === slot) taken.abort();
  });
  const resumed = holdLock(locks, lockOf(seat, slot), { signal: taken.signal });
  channel.postMessage({ asked: slot });
  const holds = await resumed;
  channel.close();
  return holds;
}

function answerForSlot(seat, slot, { page, openChannel }) {
  const channel = openChannel(seat);
  let closing = false;
  page.addEventListener('pagehide', () => { closing = true; });
  page.addEventListener('pageshow', () => { closing = false; });
  channel.addEventListener('message', ({ data }) => {
    if (data.asked === slot && !closing) channel.postMessage({ taken: slot });
  });
  channel.postMessage({ taken: slot });
  return slot;
}

const browserParts = () => ({ locks: navigator.locks, openChannel: (name) => new BroadcastChannel(name), page: window });

export async function claimSlot(seat, tab, browser = browserParts()) {
  const kept = Number.parseInt(tab?.getItem(seat) ?? '', 10);
  if (kept >= 0 && kept < SLOTS && await resumeSlot(seat, kept, browser)) return answerForSlot(seat, kept, browser);
  for (let slot = 0; slot < SLOTS; slot += 1) {
    if (await holdLock(browser.locks, lockOf(seat, slot), { ifAvailable: true })) return answerForSlot(seat, slot, browser);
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
