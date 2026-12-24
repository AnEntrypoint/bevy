import { Context } from "./context.mjs";
import { Mount } from "./life.mjs";

const spanOf = (cadence, tick) => {
  if (cadence === undefined || cadence === null) return 0;
  if (typeof cadence === "number") return cadence;
  const m = /^\s*([\d.]+)\s*(ms|s|m|hz)?\s*$/i.exec(cadence);
  if (!m) throw new Error(`cadence "${cadence}" is no span such as "250ms" or "1s"`);
  const n = +m[1], unit = (m[2] ?? "s").toLowerCase();
  return unit === "ms" ? n / 1000 : unit === "m" ? n * 60 : unit === "hz" ? 1 / n : n;
};

export function cronMatches(schedule, date) {
  const fields = schedule.trim().split(/\s+/), now = [date.getUTCMinutes(), date.getUTCHours(), date.getUTCDate(), date.getUTCMonth() + 1, date.getUTCDay()], low = [0, 0, 1, 1, 0], high = [59, 23, 31, 12, 6];
  if (fields.length !== 5) throw new Error(`cron "${schedule}" needs five fields`);
  return fields.every((field, i) => field.split(",").some((part) => {
    const [range, step = "1"] = part.split("/"), [a, b] = range === "*" ? [low[i], high[i]] : range.includes("-") ? range.split("-").map(Number) : [+range, part.includes("/") ? high[i] : +range];
    const v = i === 4 && now[i] === 0 && a === 7 ? 7 : now[i];
    return v >= a && v <= b && (v - a) % +step === 0;
  }));
}

export class Programs {
  constructor(world) {
    this.world = world;
    this.list = [];
    this.minute = null;
  }

  add(path, row, kind) {
    const { path: file, params } = this.world.scripts.split(path), old = this.list.find((p) => p.path === file && p.row === row);
    if (old) { old.kinds.add(kind); return old; }
    const mount = new Mount(row, file, params, this.list.length);
    mount.ctx = new Context(this.world, row, mount);
    mount.kinds = new Set([kind]);
    mount.span = 0;
    mount.nextAt = 0;
    mount.toldAt = -1;
    this.list.push(mount);
    return mount;
  }

  begin() {
    const { site, root } = this.world, config = site.config ?? {};
    if (site.sims?.world) this.add(site.sims.world, root, "sim");
    for (const ref of config.engine?.behaviors ?? []) this.add(ref, root, "engine");
    for (const { script } of config.engine?.crons ?? []) this.add(script, root, "cron");
  }

  open(lot) {
    const { site } = this.world, name = lot.row.id;
    if (site.sims?.places?.[name]) this.add(site.sims.places[name], lot.row, "sim");
    for (const hook of ["admits", "onArrive", "onLeave"]) { const ref = lot.row.data.policy?.[hook]; if (ref) this.add(ref, lot.row, hook); }
  }

  close(lot) {
    for (const p of this.list) if (p.row === lot.row) { p.gone = true; for (const off of p.ears) off(); this.world.dropCursors(p); }
    this.list = this.list.filter((p) => !p.gone);
  }

  ready(mount) {
    if (mount.module === null) {
      mount.module = this.world.scripts.need(mount.path);
      if (mount.module === null) return false;
      try { mount.span = spanOf(mount.module.cadence); } catch (error) { this.world.fault(error, { script: mount.path, hook: "cadence" }); }
    }
    if (!mount.born) {
      mount.born = true;
      for (const [name, ear] of Object.entries(mount.module.ears ?? {})) this.world.life.listen(mount, name, ear, {});
    }
    return true;
  }

  find(row, path) { const p = this.list.find((one) => one.row === row && one.path === path); return p !== undefined && this.ready(p) ? p : null; }

  runs(mount) { return this.world.ports.rooms?.runsProgram?.(mount.row.kind === "world" ? null : mount.row.id) ?? true; }

  step() {
    const { world } = this;
    for (const mount of this.list) {
      if (!mount.kinds.has("sim") && !mount.kinds.has("engine")) continue;
      if (!this.runs(mount) || !this.ready(mount) || !mount.module.tick) continue;
      const lot = world.lotOf(mount.row), now = lot.clock;
      if (mount.row.kind === "place" && lot.players.size === 0) continue;
      if (mount.span > 0) {
        if (now + 1e-6 < mount.nextAt) continue;
        mount.nextAt = mount.nextAt === 0 || now - mount.nextAt > mount.span ? now + mount.span : mount.nextAt + mount.span;
      }
      const dt = mount.toldAt < 0 ? Math.max(mount.span, world.tickSeconds) : now - mount.toldAt;
      mount.toldAt = now;
      mount.ctx.dt = dt;
      mount.ctx.gapMs = dt * 1000;
      world.life.call(mount, "tick", dt);
    }
    this.crons();
  }

  crons() {
    const { world } = this, list = world.root.data.engine?.crons;
    if (!list?.length) return;
    const minute = Math.floor(world.now() / 60000);
    if (this.minute === minute) return;
    const first = this.minute === null;
    this.minute = minute;
    if (first || !(world.ports.rooms?.isHost ?? true)) return;
    for (const { schedule, script } of list) try {
      if (!cronMatches(schedule, new Date(minute * 60000))) continue;
      const mount = this.add(script, world.root, "cron");
      if (this.ready(mount)) world.life.call(mount, "cron");
    } catch (error) { world.fault(error, { script: "world.config.yaml", hook: "engine.crons" }); }
  }

  greet(hook, player, lot) {
    const { world } = this;
    if (!(world.ports.rooms?.isHost ?? true)) return;
    for (const mount of [...this.list]) {
      const own = mount.row === world.root ? mount.kinds.has("engine") || mount.kinds.has("sim") : mount.row === lot?.row && (mount.kinds.has(hook) || mount.kinds.has("sim"));
      if (!own || !this.ready(mount) || !mount.module[hook]) continue;
      const ctx = new Context(world, mount.row, mount);
      ctx.held = lot?.row.id ?? player.place;
      world.life.within(mount, hook, () => mount.module[hook](ctx, world.handle(player)));
    }
  }

  admits(player, lot, from) {
    const ref = lot.row.data.policy?.admits;
    if (!ref) return true;
    const mount = this.add(ref, lot.row, "admits");
    if (!this.ready(mount) || !mount.module.admits) return true;
    mount.ctx.crossing = { actor: { id: player.id, attachment: player.parent === null ? "loose" : "attached" }, from };
    const answer = this.world.life.call(mount, "admits", this.world.handle(player));
    mount.ctx.crossing = undefined;
    return answer === undefined ? true : answer;
  }
}
