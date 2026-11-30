export const SNAPSHOT_RECORD_BYTES = 16;

export const sees = (player, entity, radius2) => {
  if (entity.owner === player.owner) return true;
  const dx = entity.x - player.x;
  const dy = entity.y - player.y;
  return dx * dx + dy * dy <= radius2;
};

export const visibleSet = (player, entities, radius2) => {
  const out = new Map();
  for (const entity of entities) {
    if (sees(player, entity, radius2)) out.set(entity.id, entity);
  }
  return out;
};

const same = (a, b) => a.x === b.x && a.y === b.y && a.hp === b.hp && a.owner === b.owner;

export const deltaFor = (previous, next) => {
  const upserts = [];
  const removes = [];
  for (const [id, entity] of next) {
    const before = previous.get(id);
    if (!before || !same(before, entity)) upserts.push(entity);
  }
  for (const id of previous.keys()) {
    if (!next.has(id)) removes.push(id);
  }
  return { upserts, removes };
};

export const applyDelta = (view, delta) => {
  for (const entity of delta.upserts) view.set(entity.id, { ...entity });
  for (const id of delta.removes) view.delete(id);
  return view;
};

export const encodeSnapshot = (tick, delta) => {
  const bytes = new Uint8Array(12 + (delta.upserts.length + delta.removes.length) * SNAPSHOT_RECORD_BYTES);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, tick, true);
  view.setUint32(4, delta.upserts.length, true);
  view.setUint32(8, delta.removes.length, true);
  let at = 12;
  for (const entity of delta.upserts) {
    view.setUint32(at, entity.id, true);
    view.setInt32(at + 4, entity.x, true);
    view.setInt32(at + 8, entity.y, true);
    view.setUint8(at + 12, entity.hp);
    view.setUint8(at + 13, entity.owner);
    at += SNAPSHOT_RECORD_BYTES;
  }
  for (const id of delta.removes) {
    view.setUint32(at, id, true);
    at += SNAPSHOT_RECORD_BYTES;
  }
  return bytes;
};

export const decodeSnapshot = (bytes) => {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const tick = view.getUint32(0, true);
  const upserts = view.getUint32(4, true);
  const removes = view.getUint32(8, true);
  const upsertList = [];
  const removeList = [];
  let at = 12;
  for (let i = 0; i < upserts; i += 1) {
    upsertList.push({ id: view.getUint32(at, true), x: view.getInt32(at + 4, true), y: view.getInt32(at + 8, true), hp: view.getUint8(at + 12), owner: view.getUint8(at + 13) });
    at += SNAPSHOT_RECORD_BYTES;
  }
  for (let i = 0; i < removes; i += 1) {
    removeList.push(view.getUint32(at, true));
    at += SNAPSHOT_RECORD_BYTES;
  }
  return { tick, delta: { upserts: upsertList, removes: removeList } };
};
