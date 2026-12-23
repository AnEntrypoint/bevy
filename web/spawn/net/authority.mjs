let replica = null;
let memory = null;
const said = new WeakMap();

export function bind(nextReplica, nextMemory) {
  replica = nextReplica;
  memory = nextMemory;
}

const writes = (thing) => {
  const row = memory.rowOfThing(thing);
  if (row === -1) return true;
  return row >= 0 && row < replica.size && (replica.mine[row] === 1 || replica.alive[row] === 0);
};

export function hasAuthority(thing) {
  if (thing === null || thing === undefined) return false;
  if (replica === null) return true;
  return writes(thing);
}

export function runs(thing) {
  if (replica === null) return 1;
  if (thing === null || thing === undefined) return replica.isHost ? 1 : 0;
  if (typeof thing !== 'object') return replica.isHost ? 1 : 0;
  const own = said.get(thing);
  if (own !== undefined) return own ? 1 : 0;
  const row = memory.rowOfThing(thing);
  if (row >= 0) return replica.mine[row] === 1 || replica.alive[row] !== 1 ? 1 : 0;
  if (row === -1) return 1;
  const near = thing.a ?? thing.b ?? thing.thing;
  return near !== undefined && near !== null && typeof near === 'object' ? (writes(near) ? 1 : 0) : replica.isHost ? 1 : 0;
}

export function withAuthority(list, judge) {
  const walk = list[Symbol.iterator].bind(list);
  Object.defineProperty(list, Symbol.iterator, {
    configurable: true,
    value: function* judged() {
      let at = 0;
      const items = { [Symbol.iterator]: walk };
      for (const item of items) {
        if (item !== null && typeof item === 'object') said.set(item, Boolean(judge(item, at)));
        at += 1;
        yield item;
      }
    },
  });
  return list;
}

export const isRoomDevice = () => replica === null || replica.isHost;
