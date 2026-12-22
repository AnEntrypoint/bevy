const STORE = 'wireweave-hosts';
const ROOMS_KEPT = 64;
const KEY = /^[0-9a-f]{64}$/;

function read() {
  try {
    const rooms = JSON.parse(localStorage.getItem(STORE) ?? '[]');
    return Array.isArray(rooms) ? rooms.filter((entry) => Array.isArray(entry) && KEY.test(entry[1])) : [];
  } catch {
    return [];
  }
}

export function knownHost(room) {
  return read().find(([name]) => name === room)?.[1] ?? null;
}

export function rememberHost(room, key) {
  const rooms = read().filter(([name]) => name !== room);
  rooms.push([room, key]);
  try {
    localStorage.setItem(STORE, JSON.stringify(rooms.slice(-ROOMS_KEPT)));
    return true;
  } catch {
    return false;
  }
}
