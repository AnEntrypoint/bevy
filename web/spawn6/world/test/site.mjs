import { createWorld } from "../world.mjs";

export const siteOf = ({ config = {}, places = {}, scripts = {}, sims = {}, mods = {}, assets = {}, reads = [], files = [] } = {}) => ({
  generation: "6", id: "test", config, mods, assets, files, reads, sims, lines: {}, read: async (path) => `text of ${path}`,
  places: Object.fromEntries(Object.entries(places).map(([name, { rows = [], ...its }]) => [name, { config: its, rows }])),
  scripts: Object.fromEntries(Object.entries(scripts).map(([path, module]) => [path, () => Promise.resolve(module)])),
  order: Object.keys(scripts),
});

export async function start(its = {}, { ports = {}, joins = true } = {}) {
  const world = createWorld(siteOf(its), ports), faults = [];
  world.onFault((fault) => faults.push(fault));
  await world.load();
  world.begin();
  const player = joins ? world.join({ clientId: "me", userId: "u1", displayName: "Me", isLocal: true }) : null;
  return { world, player, faults, run: (n) => { for (let i = 0; i < n; i++) world.step(); }, on: (id) => world.handle(world.row(id)) };
}

export const main = (rows = [], more = {}) => ({ main: { rows, ...more } });
