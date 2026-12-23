import { Table, roomOf } from './table.mjs';

const schema = [
  { name: 'at', fields: [['at', 'position']] },
  { name: 'rotation', fields: [['value', 'vec3f']] },
  { name: 'player', fields: [['value', 'player']] },
  { name: 'score', fields: [['points', 'i32'], ['fuel', 'f32'], ['label', 'text'], ['by', 'thing'], ['bag', 'u32[]'], ['grid', 'f32[40]']] },
  { name: 'tag', fields: [] },
  { name: 'tally', fields: [['sum', 'u32']] },
];
const blocks = [
  { key: 'tally', has: { tally: { sum: 0 } } },
  ...Array.from({ length: 12 }, (_, i) => ({ key: `f${i}`, has: { at: { at: [1, i * 3, 0, 0] }, rotation: {}, score: {} } })),
  { key: 'you', per: true, has: { at: { at: [1, 1, 0, 1] }, rotation: {}, score: {}, player: {} } },
];
const YOU = 2147483648 + 13;
const tallyOf = (page) => page.net.replica.rowOf(0, 1);

const dump = (page) => {
  const { replica } = page.net;
  const { memory } = page;
  const name = (row) => (row < 0 ? 'none' : `${replica.ida[row]}:${replica.idn[row]}`);
  const out = {};
  for (let row = 1; row < memory.alive.length; row += 1) {
    if (!memory.alive[row]) continue;
    const its = {};
    for (const prop of memory.props) {
      if (memory.address(prop.id, row) === 0) continue;
      its[prop.name] = Object.fromEntries(prop.fields.map((field) => {
        const value = memory.get(row, prop.name, field.name);
        return [field.name, field.type === 'thing' ? name(memory.rowOfHandle(value)) : value];
      }));
    }
    out[name(row)] = its;
  }
  return Object.fromEntries(Object.entries(out).sort(([a], [b]) => (a < b ? -1 : 1)));
};

const differences = (one, other) => {
  const found = [];
  for (const thing of new Set([...Object.keys(one), ...Object.keys(other)])) {
    if (!one[thing] || !other[thing]) {
      found.push(`${thing} only on ${one[thing] ? 'first' : 'other'}`);
      continue;
    }
    for (const prop of new Set([...Object.keys(one[thing]), ...Object.keys(other[thing])])) {
      const [a, b] = [one[thing][prop], other[thing][prop]];
      if (!a || !b) {
        found.push(`${thing}.${prop} only on ${a ? 'first' : 'other'}`);
        continue;
      }
      for (const field of Object.keys(a)) {
        const [x, y] = [JSON.stringify(a[field]), JSON.stringify(b[field])];
        if (x !== y) found.push(`${thing}.${prop}.${field} ${x.slice(0, 60)} | ${y.slice(0, 60)}`);
      }
    }
  }
  return found;
};

const play = (table, chance, added) => (page) => {
  const { memory } = page;
  const pick = (list) => list[Math.floor(chance() * list.length)];
  if (chance() < 0.2) {
    memory.add(tallyOf(page), 'tally', 'sum', 1);
    added.sum += 1;
  }
  const own = page.net.replica.rowOf(page.net.me, YOU);
  memory.set(own, 'at', 'at', [1, Math.sin(table.time / 900) * 20, 0, page.net.slot]);
  if (chance() > 0.25) return;
  const things = memory.having('score').filter((row) => row !== own);
  if (things.length === 0) return;
  const row = pick(things);
  const turn = chance();
  if (turn < 0.2) memory.set(row, 'score', 'points', Math.floor(chance() * 1000) - 500);
  else if (turn < 0.35) memory.add(row, 'score', 'points', 3);
  else if (turn < 0.45) memory.set(row, 'score', 'label', 'w'.repeat(Math.floor(chance() * (chance() < 0.1 ? 3000 : 40))));
  else if (turn < 0.55) memory.set(row, 'score', 'by', memory.handleOf(pick(things)));
  else if (turn < 0.6) memory.set(row, 'score', 'bag', Array.from({ length: Math.floor(chance() * 9) }, () => Math.floor(chance() * 99999)));
  else if (turn < 0.65) memory.set(row, 'score', 'grid', Array.from({ length: 40 }, () => chance()));
  else if (turn < 0.75 && memory.address(memory.prop('at').id, row)) memory.set(row, 'at', 'at', [1 + Math.floor(chance() * 2), chance() * 90, 0, chance() * 90]);
  else if (turn < 0.8 && memory.address(memory.prop('rotation').id, row)) memory.set(row, 'rotation', 'value', [chance(), chance() * 6, 0]);
  else if (turn < 0.9) memory.spawn({ at: { at: [1, chance() * 50, 0, 0] }, score: { points: 1, by: memory.handleOf(row) }, ...(chance() < 0.3 ? { tag: {} } : {}) });
  else if (turn < 0.94) {
    if (page.net.replica.origin[row] !== 2) memory.destroy(row);
  } else {
    const tag = memory.prop('tag').id;
    if (memory.address(tag, row)) {
      memory.detach(tag, row);
      memory.events.push([2, tag, row]);
    } else {
      memory.attach(tag, row);
      memory.events.push([1, tag, row]);
    }
  }
};

const chanceOf = (seed) => {
  let state = seed * 7919 + 13;
  return () => {
    state = (Math.imul(state ^ (state >>> 15), 2246822519) + 3266489917) >>> 0;
    return state / 4294967296;
  };
};

const seedIds = (seed) => {
  const chance = chanceOf(seed + 5000);
  globalThis.crypto.getRandomValues = (into) => {
    for (let i = 0; i < into.length; i += 1) into[i] = 1 + Math.floor(chance() * 4294967294);
    return into;
  };
};

export async function soak(seed, begun = () => {}) {
  const slow = seed % 2 === 0;
  seedIds(seed);
  const table = new Table(slow ? { seed, delay: 300, jitter: 60, loss: 0.1, rate: 12000, meet: 900 } : { seed, loss: 0.02 });
  Date.now = () => 1e12 + Math.round(table.time);
  const added = { sum: 0 };
  const tick = play(table, chanceOf(seed), added);
  const pages = [await table.open('p0', { schema, blocks })];
  await table.run(400);
  for (let i = 1; i < 4; i += 1) pages.push(await table.open(`p${i}`, { schema, blocks, room: roomOf(pages[0]) }));
  begun(pages, table);
  for (const page of pages) page.memory.set(page.net.replica.rowOf(page.net.me, YOU), 'player', 'value', page.net.me);
  const joined = await table.until(() => pages.slice(1).every((page) => page.net.replica.up?.number === pages[0].net.me), 30000);
  for (const page of pages) page.tick = tick;
  await table.run(9000);
  const gone = seed % 3;
  if (gone === 1) {
    pages[0].net.leave();
    pages[0].dead = true;
  }
  if (gone === 2) pages[0].net.hidden(true);
  await table.run(9000);
  for (const page of pages) page.tick = () => {};
  await table.run(slow ? 40000 : 15000);
  const left = pages.filter((page) => !page.dead);
  const [first, ...others] = left.map(dump);
  return {
    joined, left, added: added.sum, whole: gone !== 1,
    tally: left[0].memory.get(tallyOf(left[0]), 'tally', 'sum'),
    wrong: others.flatMap((other, i) => differences(first, other).map((line) => `${left[i + 1].name}: ${line}`)),
  };
}
