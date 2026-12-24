import { hashOf } from "./value.mjs";
import { Context } from "./context.mjs";
import { idOf } from "./away.mjs";
import { SOCIAL } from "./social.mjs";

const NEAR = 500, CHECK = 15, NAMING = ["id", "attachTo", "target", "follow"], LINES = 200, CROWD = 10, EARSHOT = 40;
const ACTED = new Set(["impulse", "settle", "wake"]), SHOWN = new Set(["hitstop", "slowMo", "replay", "zoomTo", "milestone", "stat"]), OWN = new Set(["partyAdd", "partyCancel", "partyJoin", "partyLeave", "partyPortal", "guildAdd", "guildKick", "guildRank"]);
const byTurn = (a, b) => a.order - b.order || a.row.serial - b.row.serial || a.index - b.index;

export class Mount {
  constructor(row, path, params, index) {
    this.row = row;
    this.path = path;
    this.params = params;
    this.index = index;
    this.module = null;
    this.ctx = null;
    this.order = row.data.tick?.order ?? 0;
    this.post = row.data.tick?.phase === "post";
    this.every = 1;
    this.phase = 0;
    this.radius = NEAR;
    this.born = false;
    this.gone = false;
    this.asleep = false;
    this.wakeEntry = null;
    this.live = false;
    this.far = false;
    this.ears = [];
    this.lastAt = -1;
    this.listed = { update: false, post: false, lateUpdate: false };
    this.cursors = null;
    this.greeted = false;
  }
}

export class Life {
  constructor(world) {
    this.world = world;
    this.due = null;
    this.lists = { update: [], post: [], lateUpdate: [] };
    this.spread = new Map();
    this.added = { update: [], post: [], lateUpdate: [] };
    this.dropped = { update: false, post: false, lateUpdate: false };
    this.births = [];
    this.waiting = new Set();
    this.ears = new Map();
    this.queue = [];
    this.next = [];
    this.soon = [];
    this.inputs = new Set();
    this.scriptMs = 0;
    this.scratch = [];
    this.lines = [];
  }

  refsOf(row) {
    const b = row.data.behavior, own = b === undefined || b === null ? [] : Array.isArray(b) ? b : [b];
    return row.extra === undefined ? own : [...own, ...row.extra];
  }

  mountAll(row) {
    const refs = this.refsOf(row), old = row.mounts, kept = new Set();
    if (refs.length === 0 && old.length === 0) return;
    row.mounts = refs.map((ref, index) => {
      const { path, params } = this.world.scripts.split(ref), same = old.find((m) => !kept.has(m) && m.path === path && JSON.stringify(m.params) === JSON.stringify(params));
      if (same !== undefined) { same.index = index; kept.add(same); return same; }
      const mount = new Mount(row, path, params, index);
      mount.ctx = new Context(this.world, row, mount);
      return mount;
    });
    for (const m of old) if (!kept.has(m)) this.unmount(m, true);
    for (const m of row.mounts) if (!kept.has(m)) this.arrive(m);
  }

  arrive(mount) {
    const module = this.world.scripts.need(mount.path);
    if (module === null) { this.waiting.add(mount); return; }
    this.bind(mount, module);
  }

  bind(mount, module) {
    mount.module = module;
    const schedule = module.updateSchedule, every = schedule?.every;
    if (every !== undefined) mount.every = Math.max(1, Math.round(typeof every === "number" ? every : every.seconds / this.world.tickSeconds));
    if (mount.every > 1) mount.phase = hashOf(mount.row.id) % mount.every;
    if (schedule?.near?.radius !== undefined) mount.radius = schedule.near.radius;
    if (mount.row.runs) this.births.push(mount);
  }

  settle() {
    for (const path of this.world.scripts.arrived.splice(0)) for (const mount of this.waiting) if (mount.path === path) {
      this.waiting.delete(mount);
      if (!mount.gone) this.bind(mount, this.world.scripts.get(path));
    }
  }

  birth() {
    for (let i = 0; i < this.births.length; i++) {
      const mount = this.births[i];
      if (mount.gone || mount.born || !mount.row.runs || !mount.row.alive) continue;
      mount.born = true;
      for (const name of Object.keys(mount.module.ears ?? {})) this.listen(mount, name, mount.module.ears[name], {});
      if (mount.module.onInput) this.inputs.add(mount);
      this.activate(mount);
      this.spawned(mount);
    }
    this.births.length = 0;
  }

  spawned(mount) {
    const { world } = this, { row, path } = mount;
    if (mount.module.onSpawn === undefined) return;
    const done = row.data["~born"], again = Array.isArray(done) && done.includes(path);
    if (again) {
      world.quiet = true;
      try { this.call(mount, "onSpawn"); } finally { world.quiet = false; }
      return;
    }
    this.call(mount, "onSpawn");
    if (row.alive && !row.local && row.kind !== "camera") world.setPath(row, "~born", [...(done ?? []), path]);
  }

  activate(mount) {
    if (mount.live || mount.gone || mount.asleep || !mount.born || mount.far) return;
    if (!mount.module.update && !mount.module.lateUpdate) return;
    if (!this.isNear(mount)) { mount.far = true; this.world.lotOf(mount.row).far.add(mount); return; }
    mount.live = true;
    if (mount.row.kind === "camera") return;
    if (mount.module.update) this.added[mount.post ? "post" : "update"].push(mount);
    if (mount.module.lateUpdate) this.added.lateUpdate.push(mount);
  }

  rest(mount) {
    if (!mount.live) return;
    mount.live = false;
    this.dropped.update = this.dropped.post = this.dropped.lateUpdate = true;
  }

  isNear(mount) {
    const { row } = mount;
    if (row.kind !== "object" || !row.placed || row.data.simulatedBy === "platform") return true;
    const world = this.world, r2 = mount.radius * mount.radius;
    const at = world.feetOf(row);
    for (const player of world.lotOf(row).players) {
      const p = world.feetOf(player);
      if ((p.x - at.x) ** 2 + (p.y - at.y) ** 2 + (p.z - at.z) ** 2 <= r2) return true;
    }
    return false;
  }

  roll(name) {
    const list = this.lists[name], added = this.added[name];
    if (this.dropped[name]) {
      let n = 0;
      for (const mount of list) if (mount.live) list[n++] = mount; else mount.listed[name] = false;
      list.length = n;
      this.dropped[name] = false;
    }
    if (added.length > 0) {
      let sort = false;
      for (const mount of added) if (mount.live && !mount.listed[name]) { mount.listed[name] = true; sort ||= list.length > 0 && byTurn(list[list.length - 1], mount) > 0; list.push(mount); }
      added.length = 0;
      if (sort) list.sort(byTurn);
    }
    return list;
  }

  run(name) {
    const list = this.roll(name), { tick, tickSeconds } = this.world, hook = name === "lateUpdate" ? name : "update", n = list.length;
    for (let i = 0; i < n; i++) {
      const mount = list[i];
      if (!mount.live || mount.row.alive === false) continue;
      const lot = this.world.lotOf(mount.row);
      if (mount.every > 1 && hook === "update") {
        if ((tick + mount.phase) % mount.every !== 0) continue;
      }
      if (mount.radius !== Infinity && (tick + mount.row.num) % CHECK === 0 && mount.row.kind === "object" && !this.isNear(mount)) { this.rest(mount); mount.far = true; lot.far.add(mount); continue; }
      const ticks = hook === "update" ? mount.every : 1, dt = tickSeconds * ticks * lot.pace, { ctx } = mount;
      ctx.dt = dt;
      ctx.gapMs = mount.lastAt < 0 ? dt * 1000 : (tick - mount.lastAt) * tickSeconds * 1000;
      if (hook === "update") mount.lastAt = tick;
      this.call(mount, hook, dt);
    }
  }

  approach(now = false) {
    if (!now && this.world.tick % CHECK !== 0) return;
    for (const lot of this.world.lots.values()) for (const mount of lot.far) if (mount.gone || this.isNear(mount)) { lot.far.delete(mount); mount.far = false; this.activate(mount); }
  }

  call(mount, hook, a, b) {
    const fn = typeof hook === "function" ? hook : mount.module?.[hook];
    if (fn === undefined || fn === null) return undefined;
    if (typeof fn !== "function") { this.world.fault(new Error(`${hook} is not a function`), { script: mount.path, hook, rowId: mount.row.id }); return undefined; }
    return this.within(mount, typeof hook === "function" ? "handler" : hook, () => fn(mount.ctx, a, b));
  }

  within(mount, hook, fn) {
    const { world } = this, before = world.running;
    world.running = mount.ctx;
    try {
      const out = fn();
      if (out !== null && typeof out === "object" && typeof out.then === "function") out.then(undefined, (error) => this.broke(error, mount, hook));
      return out;
    } catch (error) {
      this.broke(error, mount, hook);
      return undefined;
    } finally {
      world.running = before;
    }
  }

  broke(error, mount, hook) {
    const fault = this.world.fault(error, { script: mount.path, hook, rowId: mount.row.id });
    (mount.row.health ??= new Map()).set(`${mount.path}:${hook}`, { hook, script: mount.path, error: fault.message, line: fault.line === null ? undefined : `${fault.script}:${fault.line}`, tick: this.world.tick, running: "running", count: fault.count });
  }

  tell(row, hook, a, b) {
    let answer;
    if (row.asleep > 0) this.wake(row);
    for (const mount of row.mounts) if (mount.born && row.alive && mount.module?.[hook] !== undefined) { const one = this.call(mount, hook, a, b); if (one !== undefined) answer = one; }
    return answer;
  }

  sleep(mount, seconds) {
    if (mount.asleep) return;
    mount.asleep = true;
    mount.row.asleep++;
    this.rest(mount);
    if (seconds !== undefined && seconds !== null && Number.isFinite(seconds)) mount.wakeEntry = this.world.lotOf(mount.row).due.add(this.world.timeOf(mount.row.place) + seconds, { kind: "wake", mount });
  }

  stir(mount) {
    if (!mount.asleep) return;
    mount.asleep = false;
    mount.row.asleep--;
    if (mount.wakeEntry !== null) { mount.wakeEntry.off = true; mount.wakeEntry = null; }
    this.activate(mount);
  }

  wake(row) {
    if (row.asleep === 0) return;
    const by = this.world.running?.mount;
    for (const mount of row.mounts) if (mount !== by) this.stir(mount);
  }

  unmount(mount, dies) {
    if (mount.gone) return;
    if (dies && mount.born && mount.row.runs) this.call(mount, "onDestroy");
    mount.gone = true;
    if (mount.asleep) mount.row.asleep--;
    if (mount.wakeEntry !== null) mount.wakeEntry.off = true;
    this.rest(mount);
    for (const off of mount.ears) off();
    this.inputs.delete(mount);
    this.waiting.delete(mount);
    this.world.dropCursors(mount);
  }

  judge(row, runs) {
    if (row.runs === runs) return;
    row.runs = runs;
    if (!runs) {
      for (const mount of row.mounts) {
        this.rest(mount);
        for (const off of mount.ears.splice(0)) off();
        this.inputs.delete(mount);
        if (mount.asleep) { mount.asleep = false; row.asleep--; if (mount.wakeEntry !== null) mount.wakeEntry.off = true; }
        mount.born = false;
      }
      for (const entry of row.timers?.values() ?? []) entry.off = true;
      row.timers = null;
      return;
    }
    for (const mount of row.mounts) if (mount.module !== null) this.births.push(mount);
    for (const id in row.data["~timers"] ?? {}) this.arm(row, id);
  }

  after(ctx, seconds, hook, payload) {
    if (!Number.isFinite(seconds)) throw new Error(`ctx.after(${seconds}): seconds must be a number`);
    if (this.world.quiet && typeof hook === "string") return this.world.newId();
    const { world } = this, { row, mount } = ctx, id = world.newId(), at = world.timeOf(world.placeNameOf(ctx)) + Math.max(0, seconds);
    if (typeof hook === "function") {
      (row.timers ??= new Map()).set(id, world.lotOf(row).due.add(at, { kind: "call", row, id, mount, fn: hook, payload }));
      return id;
    }
    if (mount?.module && typeof mount.module[hook] !== "function") throw new Error(`ctx.after: ${mount.path} exports no ${hook}`);
    world.setPath(row, `~timers.${id}`, { script: mount?.path ?? null, hook, at, payload: world.plain(payload) });
    if (!row.timers?.has(id)) this.arm(row, id);
    return id;
  }

  arm(row, id) {
    const said = row.data["~timers"]?.[id], old = row.timers?.get(id);
    if (old !== undefined) { if (said !== undefined && old.at === said.at) return; old.off = true; row.timers.delete(id); }
    if (said === undefined || !row.runs || !row.alive) return;
    (row.timers ??= new Map()).set(id, this.world.lotOf(row).due.add(said.at, { kind: "hook", row, id }));
  }

  cancel(id) {
    if (this.world.quiet) return;
    const row = this.world.rowWithTimer(id);
    if (row === null) return;
    row.timers.get(id).off = true;
    row.timers.delete(id);
    if (row.data["~timers"]?.[id] !== undefined) this.world.setPath(row, `~timers.${id}`, undefined);
  }

  timersOf(id) {
    const { world } = this, row = world.row(id), out = [];
    for (const [key, entry] of row?.timers ?? []) {
      const left = Math.max(0, entry.at - world.timeOf(row.kind === "place" ? row.id : row.place));
      out.push({ id: key, ownerId: row.name, dueInTicks: Math.ceil(left / world.tickSeconds), dueInSeconds: left, engineOwned: false, hook: row.data["~timers"]?.[key]?.hook });
    }
    return out;
  }

  ring(lot) {
    for (;;) {
      const entry = lot.due.take(lot.clock);
      if (entry === null) return;
      const { what } = entry;
      if (what.kind === "wake") { what.mount.wakeEntry = null; this.stir(what.mount); continue; }
      if (what.kind === "die") { this.world.destroy(what.row.id); continue; }
      const { row, id } = what;
      row.timers?.delete(id);
      if (!row.alive) continue;
      if (what.kind === "call") { if (what.mount && !what.mount.gone) this.call(what.mount, what.fn, what.payload); continue; }
      const said = row.data["~timers"]?.[id];
      if (said === undefined) continue;
      this.world.setPath(row, `~timers.${id}`, undefined);
      const mount = row.mounts.find((m) => m.path === said.script) ?? this.world.programs.find(row, said.script);
      if (row.asleep > 0) this.wake(row);
      if (mount) this.call(mount, said.hook, said.payload);
    }
  }

  later(ctx, fn) { this.soon.push({ mount: ctx.mount, fn }); }

  flushSoon() {
    const now = this.soon;
    if (now.length === 0) return;
    this.soon = [];
    for (const { mount, fn } of now) if (mount === null || mount === undefined) fn(); else if (!mount.gone) this.within(mount, "job", fn);
  }

  listen(mount, name, handler, { place, once = false }) {
    if (typeof handler !== "function") { this.world.fault(new Error(`the ear ${name} is not a function`), { script: mount.path, hook: "ears", rowId: mount.row.id }); return () => {}; }
    let set = this.ears.get(name);
    if (set === undefined) this.ears.set(name, (set = new Set()));
    const one = { mount, handler, place, once };
    const off = () => { set.delete(one); };
    one.off = off;
    set.add(one);
    mount.ears.push(off);
    return off;
  }

  on(ctx, name, handler, options = {}) { return this.listen(ctx.mount, name, handler, options); }

  emit(ctx, name, payload = {}, options = {}) {
    if (typeof name !== "string") throw new Error("ctx.emit needs the name of an event");
    const { world } = this, row = ctx.row, place = options.place ?? world.placeNameOf(ctx), body = world.plain(payload), id = world.newId();
    if (body !== null && typeof body === "object") for (const key of NAMING) if (typeof body[key] === "string") body[key] = world.keyOf(body[key]);
    if (body !== null && typeof body === "object" && !Array.isArray(body) && name === "playSound") body.soundId = id;
    if (world.quiet) return id;
    const target = options.to === undefined ? null : world.find(options.to), door = options.via === undefined ? null : world.find(options.via);
    if (target === null && typeof options.to === "string" && options.to.startsWith("world:")) world.services.once(`to ${options.to}`, `ctx.emit: nothing here has the address ${options.to}`);
    const event = { id, name, payload: body, sourceId: row.id, place, placeId: place, to: options.to === undefined ? undefined : target?.id ?? idOf(options.to), audience: world.plain(options.audience), tick: world.tick, local: row.local };
    if (name === "say" && ctx.mount === null && row.kind === "player") event.spoken = true;
    if (options.via !== undefined) event.via = door?.id ?? idOf(options.via);
    if (door !== null || (target !== null && target.kind === "object" && target.place !== place)) event.origin = { world: world.site.id ?? null, actor: row.name, script: ctx.mount?.path ?? null, door: door?.name ?? null, exit: door === null || target === null ? null : world.travel.exitOf(door, target.kind === "place" ? target.id : target.place), address: world.addressOf(row) };
    this.send(event, row);
    return id;
  }

  send(event, row) {
    const { world } = this;
    if (ACTED.has(event.name)) world.acted(event, row);
    if (SHOWN.has(event.name)) world.services.acted(event);
    if (OWN.has(event.name)) { world.services.social.act(event.name, event.payload, row); return; }
    world.out.events.push(event);
    (this.delivering ? this.next : this.queue).push(event);
    if (!event.local) world.ports.rooms?.event?.(event);
  }

  hear(event) {
    if (SOCIAL.has(event.name)) { this.world.services.social.hear(event); return; }
    if (event.name.startsWith("~")) { this.world.services.desk.hear(event); return; }
    if (event.id === undefined) {
      const source = this.world.row(event.sourceId), own = { id: this.world.newId(), payload: {}, tick: this.world.tick, local: source?.local ?? false, place: source?.place ?? this.world.localPlayer()?.place ?? null, ...event };
      const target = own.to === undefined ? null : this.world.row(own.to);
      this.world.out.events.push(own);
      this.next.push(own);
      if (!own.local && (target === null || !target.runs)) this.world.ports.rooms?.event?.(own);
      return;
    }
    if (ACTED.has(event.name)) this.world.acted(event, this.world.row(event.sourceId));
    if (SHOWN.has(event.name)) this.world.guarded(null, event.name, () => this.world.services.acted(event));
    this.world.far.events.push(event);
    this.next.push(event);
  }

  deliver() {
    if (this.queue.length === 0) return;
    const events = this.queue;
    this.queue = [];
    this.delivering = true;
    for (const event of events) this.hand(event);
    this.delivering = false;
    this.birth();
  }

  turn() { const { next } = this; this.next = this.queue; this.queue = next; if (this.next.length > 0) { this.queue.push(...this.next.splice(0)); } }

  hand(event) {
    const { world } = this;
    const line = event.name === "say" ? this.said(event) : undefined;
    if (line === null) return;
    const target = event.to === undefined ? null : this.reached(event.to), set = this.ears.get(event.name);
    if (set === undefined || set.size === 0) return;
    const audience = event.audience, only = audience?.player ?? (audience?.kind === "player" ? audience.id : null), spot = audience?.nearby ?? (audience?.kind === "nearby" ? audience.position : null) ?? (event.name === "noise" ? event.payload?.position : null) ?? (line !== undefined && world.countPlayers(event.place) > CROWD ? world.feetOf(world.row(event.sourceId)) : null);
    const reach = audience?.radius ?? (event.name === "noise" ? event.payload?.radius : undefined) ?? (line !== undefined ? world.root.data.earshot ?? EARSHOT : 50);
    if (event.to !== undefined && target === null) return;
    const meta = { name: event.name, sourceId: world.row(event.sourceId)?.name ?? event.sourceId, placeId: event.place, to: target?.name ?? event.to };
    if (event.origin !== undefined) meta.origin = event.origin;
    for (const one of [...set]) {
      const { mount } = one, { row } = mount;
      if (mount.gone || !row.alive || !row.runs) continue;
      if (target !== null) { if (row !== target) continue; } else {
        if (row.kind !== "world" && one.place !== "*" && event.place !== null && world.placeNameOf(mount.ctx) !== event.place && one.place !== event.place) continue;
        if (row.kind === "world" && one.place !== undefined && one.place !== event.place) continue;
        if (only !== null && only !== undefined && row.kind === "player" && row.id !== idOf(only)) continue;
        if (spot && row.placed) { const at = world.feetOf(row); if (Math.hypot(at.x - spot.x, at.y - spot.y, at.z - spot.z) > reach) continue; }
      }
      if (one.once) one.off();
      if (row.asleep > 0) this.wake(row);
      this.call(mount, one.handler, line ?? event.payload, meta);
    }
  }

  reached(key) {
    const { world } = this, row = world.row(key), home = row === null ? world.placeOfFileRow(key) : null;
    if (home === null || world.lot(home) !== null) return row;
    world.layPlace(home);
    this.birth();
    return world.row(key);
  }

  said(event) {
    const { world } = this, by = world.row(event.sourceId), isSpoken = event.spoken === true && by?.kind === "player" && (event.from === undefined || event.from === by.id);
    const line = { text: String(event.payload?.text ?? ""), scope: event.payload?.scope ?? "say", by: isSpoken ? world.handle(by) : null, kind: "text", at: world.now(), nonce: event.id };
    this.lines.push({ ...line, by: isSpoken ? { userId: by.account?.userId ?? null, displayName: by.account?.displayName ?? null } : null });
    if (this.lines.length > LINES) this.lines.shift();
    if (!isSpoken) return null;
    const hears = (path) => typeof world.scripts.get(world.scripts.split(path).path)?.onSay === "function";
    if (this.refsOf(by).some(hears)) { if (by.runs) this.tell(by, "onSay", line); return line; }
    const sims = world.programs.list.filter((mount) => mount.kinds.has("sim") && hears(mount.path)), mount = sims.find((one) => one.row.id === event.place && one.row.kind === "place") ?? sims.find((one) => one.row === world.root);
    if (mount !== undefined && world.programs.runs(mount) && world.programs.ready(mount)) {
      const ctx = new Context(world, mount.row, mount);
      ctx.held = event.place;
      this.within(mount, "onSay", () => mount.module.onSay(ctx, line));
    }
    return line;
  }

  feed() {
    const { world } = this, moved = world.ports.page?.input?.moved;
    for (const player of world.playerRows(null)) {
      const { input } = player;
      if (input === null || !player.runs) continue;
      world.aim(player, input);
      const awake = moved !== false;
      const give = (row) => {
        for (const mount of row.mounts) if (mount.born && mount.module?.onInput && (awake || !mount.asleep)) { if (mount.asleep) this.stir(mount); this.call(mount, "onInput", input); }
      };
      give(player);
      if (player.controls !== null && player.controls.alive) give(player.controls);
      if (player.account?.isLocal) {
        const rig = world.rig.row;
        if (rig !== null) give(rig);
        for (const mount of this.inputs) if (!mount.greeted && mount.row !== player && mount.row !== rig && mount.row !== player.controls) { mount.greeted = true; this.call(mount, "onInput", input); }
      }
    }
  }
}
