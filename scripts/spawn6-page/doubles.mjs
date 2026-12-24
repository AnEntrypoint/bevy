const TICK = 1 / 30;
export function createWorld(game, ports) {
  const sinks = [], heard = [], batch = { tick: 0, now: 0, spawned: [], destroyed: [], moved: [], changed: [], events: [], remote: false };
  let version = 0, time = 0;
  const row = (num, id, kind, place, data) => ({ num, id, kind, place, parent: null, children: [], data, alive: true, local: false });
  const rows = [
    row(0, '@world', 'world', null, { state: { score: 1 }, inputs: game.config.inputs, music: null }),
    row(1, 'main', 'place', null, { acoustics: { reverb: 0.3 } }), row(2, 'other', 'place', null, {}),
    row(3, 'player/me', 'player', 'main', { displayName: 'Me', state: { coins: 0 } }), row(4, 'player/you', 'player', 'main', { displayName: '<b>Kim</b>', state: {} }),
    row(5, 'camera/me', 'camera', 'main', { orientation: { source: 'look' }, sensitivity: 3, state: {} }),
    row(6, 'sign', 'object', 'main', { state: { price: 3, sold: false }, ui: '<div facing="player" width="0.4m" class="bg-red-500 p-4" style="height:200px"><h2 class="text-white">Hat {{ state.price | fixed 2 }}</h2><button id="buy" class="w-full bg-white" style="height:80px;display:block" disabled="{{ state.sold }}">Buy</button></div>' }),
    row(7, 'bell', 'object', 'main', {}), row(8, 'rack', 'object', 'main', {}),
  ];
  const byId = new Map(rows.map((its) => [its.id, its])), sites = { 3: [0, 0, 0], 4: [2, 0, -5], 6: [0, 1, -3], 7: [3, 1, 0], 8: [1, 1, -2] };
  const world = {
    tickSeconds: TICK, view: { position: [0, 1.6, 0], quaternion: [0, 0, 0, 1], yaw: 0, pitch: 0 }, ended: [], started: [], heard, inputs: [], ticks: 0, calls: 0,
    async load() {}, begin() {},
    subscribe(sink) { sinks.push(sink); return () => {}; }, onFault() {},
    step() {
      time += TICK * 1000;
      world.ticks += 1;
      if (batch.changed.length + batch.events.length + batch.spawned.length + batch.destroyed.length === 0) return;
      for (const sink of sinks) sink(batch);
      for (const list of ['changed', 'events', 'spawned', 'destroyed']) batch[list].length = 0;
    },
    frame() {},
    set(id, path, value) {
      const its = byId.get(id), parts = path.split('.'), last = parts.pop();
      let at = its.data;
      for (const part of parts) at = at[part] ??= {};
      if (value === undefined) delete at[last]; else at[last] = value;
      if (path === 'place') its.place = value;
      version += 1;
      batch.changed.push({ row: its, path, value });
    },
    emit(name, payload, sourceId, placeId = 'main') { batch.events.push({ name, payload, sourceId, placeId, id: 'e' + (world.calls += 1), at: time }); },
    row: (id) => byId.get(id) ?? null, named: (id) => byId.get(id) ?? null, contextOf: (its) => ({ emit: (name, payload) => { world.emit(name, payload, its.id); batch.events.at(-1).spoken = true; } }), rowAt: (num) => rows[num] ?? null, rows: (place) => rows.filter((its) => its.place === place),
    localPlayer: () => byId.get('player/me'), camera: () => byId.get('camera/me'), modeOf: () => '3d',
    poseOf(its, out) { const at = sites[its.num] ?? [0, 0, 0]; out[0] = at[0]; out[1] = at[1]; out[2] = at[2]; out[3] = out[4] = out[5] = 0; out[6] = 1; return out; },
    headOf(its, out) { const at = sites[its.num]; if (!at) return false; out[0] = at[0]; out[1] = at[1] + 1.8; out[2] = at[2]; return true; },
    reading(player, fn) {
      const at = version;
      let clock = false;
      const ctx = { player: { id: player.id, state: player.data.state }, world: { state: rows[0].data.state, inputs: { actions: { jump: { label: ports.page.input ? 'Space' : '' } } } }, place: { id: player.place }, now() { clock = true; return time; } };
      const value = fn(ctx, ctx.player);
      return { value, seen: { moved: () => version !== at, get clock() { return clock; } } };
    },
    look(yaw, pitch) { world.view.yaw = yaw; world.view.pitch = pitch; },
    input(clientId, state) { for (const name of Object.keys(state.pressed)) if (state.pressed[name]) world.inputs.push({ tick: world.ticks, name, data: state.actionData[name] }); world.axes = { ...state.axes }; world.heldNow = { ...state.held }; },
    hear(event) { heard.push(event); },
    soundEnded(its, said) { world.ended.push({ id: its.id, ...said }); }, soundPlaying(its, said) { world.started.push({ id: its.id, ...said }); },
  };
  return world;
}
export function createDraw(kit) {
  const focal = () => innerHeight / 2 / Math.tan(Math.PI / 6);
  let pen = null;
  return {
    async ready() { pen = kit.canvas.getContext('2d'); }, progress: { done: 1, of: 1 }, resize() {},
    frame() { const { canvas } = kit; if (canvas.width !== innerWidth) { canvas.width = innerWidth; canvas.height = innerHeight; } pen.fillStyle = '#31506e'; pen.fillRect(0, 0, canvas.width, canvas.height); const its = kit.page.panels.of(6); if (its) pen.drawImage(its.canvas, 60, innerHeight - 260, its.width / 2, its.height / 2); },
    project(x, y, z, out) { if (z >= -0.1) return false; out[2] = -z; out[0] = innerWidth / 2 + (x / -z) * focal(); out[1] = innerHeight / 2 - ((y - 1.6) / -z) * focal(); return true; },
    ray(x, y, out) { out.set([0, 1.6, 0, 0, 0, -1]); },
    pick(x, y) { const its = kit.page.panels.of(6); if (!its) return null; const u = (x - 60) / (its.width / 2), v = (y - innerHeight + 260) / (its.height / 2); return u >= 0 && u <= 1 && v >= 0 && v <= 1 ? { row: kit.world.row('sign'), distance: 3, u, v } : null; },
    async picture() { return createImageBitmap(kit.canvas); },
  };
}
export const createPhysics = () => ({ async ready() {}, step() {} });
export const createRooms = () => ({ clientId: 'me', slot: 0, now: () => Date.now(), async ready() {}, frame() {}, sent() {}, hidden() {}, leave() {}, invite: () => ({ url: 'http://localhost/?room=abc' }) });
