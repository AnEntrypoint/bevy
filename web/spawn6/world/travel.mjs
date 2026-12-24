const no = (code, message, retriable = false) => ({ crossed: false, verdict: { code, message, retriable } });

const linkOn = (row) => row.data.material?.view?.link ?? row.data.state?.link;

export function readLink(link) {
  const text = String(link ?? "").trim(), m = /^(?:(@[\w.-]+\/[\w.-]+|https?:\S+?)\s*)?(?:\+([\w.-]+))?(?:#([\w./-]+))?$/.exec(text);
  return m && text !== "" ? { world: m[1] ?? null, place: m[2] ?? null, exit: m[3] ?? null } : null;
}

export class Travel {
  constructor(world) { this.world = world; }

  spawnPoint(lot) {
    const { data } = lot.row, { world } = this;
    if (data.arrival) { const gate = world.named(data.arrival, lot.row.id); if (gate) return this.infront(gate); }
    const feet = world.pointIn(lot, data.defaultSpawnPoint ?? { x: 0, z: 0 }), turn = data.defaultSpawnRotation;
    return { feet, turn: turn === undefined || turn === null ? null : turn };
  }

  infront(gate) {
    const { world } = this, pose = new Float64Array(7);
    world.poseOf(gate, pose);
    const [x, y, z, qx, qy, qz, qw] = pose, fx = -2 * (qx * qz + qw * qy), fz = -(1 - 2 * (qx * qx + qy * qy)), n = Math.hypot(fx, fz) || 1, step = 1.2;
    const at = { x: x + (fx / n) * step, y, z: z + (fz / n) * step }, ground = world.ground(gate.place).heightAt(at.x, at.z);
    if (ground !== null && Math.abs(ground - y) < 1.5) at.y = ground;
    return { feet: at, turn: { yaw: (Math.atan2(-fx, -fz) * 180) / Math.PI } };
  }

  backTo(gate, lot) {
    for (const other of lot.rows) if (other !== gate && other.alive) { const back = linkOn(other); if (back !== undefined && readLink(back)?.exit === gate.name) return other; }
    return null;
  }

  exitOf(gate, place) { return readLink(linkOn(gate))?.exit ?? this.backTo(gate, this.world.layPlace(place))?.name ?? null; }

  cross(ctx, entity, link, options = {}) {
    const { world } = this, row = world.rowFrom(entity), to = readLink(link ?? ctx.row.data.state?.link), gate = ctx.row;
    const refuse = (out) => { this.note(row, gate, link, "refused", out.verdict, this.stepOf(row, gate)); world.life.tell(gate, "onRefuse", world.handle(row), out.verdict); return out; };
    if (to === null) return refuse(no("bad_link", `"${link}" is no address of a place`));
    if (to.world !== null) return refuse(no("other_world", "that door leads to another world of Spawn, which this site cannot reach"));
    if (row.latch !== null && row.latch === gate.id) return no("latched", "you have just come through this door");
    const name = to.place ?? row.place;
    if (!world.hasPlace(name)) {
      if (!options.createIfMissing) return refuse(no("no_place", `there is no place called ${name}`));
      world.makePlace(name, world.plain(options.createIfMissing));
    }
    const lot = world.layPlace(name);
    const answer = world.programs.admits(row, lot, row.place);
    if (answer === false) return refuse(no("denied", "you may not enter"));
    if (answer !== null && typeof answer === "object") {
      if (answer.deny !== undefined) return refuse(no("denied", typeof answer.deny === "string" ? answer.deny : answer.deny?.message ?? "you may not enter"));
      if (answer.gate !== undefined) return refuse(no("gate", typeof answer.gate === "string" ? answer.gate : answer.gate?.message ?? "you may not enter yet", true));
      if (answer.redirect !== undefined) return this.cross(ctx, entity, answer.redirect, options);
    }
    let exit = to.exit === null ? null : world.named(to.exit, name);
    if (exit !== null && exit.place !== name) exit = null;
    if (exit === null && to.exit !== null) world.fault(new Error(`the door leads to #${to.exit}, which is not in ${name}`), { script: null, hook: "cross", rowId: gate.id });
    if (exit === null && gate.kind === "object") exit = this.backTo(gate, lot);
    const spot = exit === null ? this.spawnPoint(lot) : this.infront(exit), feet = this.stepOf(row, gate);
    this.move(row, lot, spot);
    row.latch = exit?.id ?? null;
    const outcome = { crossed: true };
    this.note(row, gate, link, "crossed", null, feet);
    world.life.tell(gate, "onCross", world.handle(row), outcome);
    return outcome;
  }

  stepOf(row, gate) {
    if (row.place !== gate.place) return null;
    const [x, y, z] = this.world.poseOf(row, new Float64Array(7));
    return { x, y, z };
  }

  note(row, gate, link, state, verdict, feet) {
    const list = this.world.crossings;
    list.push({ id: this.world.newId(), entityId: row.name, actorId: gate.name, link, state, verdict, feet, at: this.world.now(), world: this.world.site.id ?? null });
    if (list.length > 256) list.shift();
  }

  move(row, lot, spot) {
    const { world } = this, before = world.lotOf(row), changes = before !== lot;
    if (changes && row.kind === "player") world.programs.greet("onLeave", row, before);
    if (row.parent !== null && row.parent.place !== lot.row.id) world.putParent(row, null);
    world.setPlace(row, lot);
    if (spot?.feet) { world.putFeet(row, spot.feet, true); if (spot.turn !== null && spot.turn !== undefined) world.putTurn(row, spot.turn); }
    if (row.runs) { world.askVelocity(row, { x: 0, y: 0, z: 0 }); if (row.account?.isLocal && spot?.turn !== undefined && spot?.turn !== null) world.rig.face(world.eulerOf(row).yaw); }
    if (changes && row.kind === "player") world.programs.greet("onArrive", row, lot);
  }

  enterPlace(ctx, id, { place, at, createIfMissing } = {}) {
    const { world } = this, row = world.row(id);
    if (row === null) return null;
    if (!world.hasPlace(place)) { if (!createIfMissing) return null; world.makePlace(place, world.plain(createIfMissing)); }
    const lot = world.layPlace(place);
    if (world.programs.admits(row, lot, row.place) === false) return null;
    const last = at === "last" ? row.lastAt?.[place] : null;
    this.move(row, lot, last ?? (at === undefined || at === "last" || at === "default" ? this.spawnPoint(lot) : { feet: world.pointIn(lot, at), turn: null }));
    return place;
  }
}
