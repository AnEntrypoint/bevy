let replica = null;
let memory = null;
const said = new Map();
const judged = new WeakMap();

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

const runsRow = (row) => (row === -1 || replica.mine[row] === 1 || replica.alive[row] !== 1 ? 1 : 0);

export function runs(thing) {
  if (replica === null) return 1;
  const host = replica.isHost ? 1 : 0;
  if (thing === null || thing === undefined) return host;
  if (said.size !== 0) {
    const own = said.get(thing);
    if (own !== undefined) return own ? 1 : 0;
  }
  const row = memory.rowOfThing(thing);
  if (row !== -2) return runsRow(row);
  if (typeof thing !== 'object') return host;
  for (const near of [thing.a, thing.b, thing.thing]) {
    if (near === null || near === undefined) continue;
    const its = memory.rowOfThing(near);
    if (its !== -2) return runsRow(its);
  }
  return host;
}

function* walked() {
  const { walk, judge } = judged.get(this);
  let at = 0;
  for (const item of { [Symbol.iterator]: walk }) {
    const before = said.get(item);
    said.set(item, Boolean(judge(item, at)));
    at += 1;
    try {
      yield item;
    } finally {
      if (before === undefined) said.delete(item);
      else said.set(item, before);
    }
  }
}

export function withAuthority(list, judge) {
  const known = judged.get(list);
  if (known !== undefined) {
    known.judge = judge;
    return list;
  }
  judged.set(list, { walk: list[Symbol.iterator].bind(list), judge });
  Object.defineProperty(list, Symbol.iterator, { configurable: true, value: walked });
  return list;
}

export const isRoomDevice = () => replica === null || replica.isHost;
