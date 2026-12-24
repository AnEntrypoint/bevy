import { ROW, plain, same } from "./value.mjs";
import { blended, quatToEuler, turned } from "./turn.mjs";
import { easingOf } from "./tweens.mjs";

const RAD = Math.PI / 180, POSE = new Float64Array(7), AHEAD = new Float64Array(3), AIM = new Float64Array(4), NEAR_M = 4;

export class Rig {
  constructor(world) {
    this.world = world;
    this.row = null;
    this.source = null;
    this.stale = true;
    this.wrote = false;
    this.api = null;
    this.eye = null;
    this.zoom = null;
    this.stillFor = 0;
    this.still = new Float64Array(8);
  }

  hold(seconds) {
    const { view } = this.world;
    if (!(seconds > 0)) throw new Error("hitstop needs a duration in seconds");
    if (this.stillFor <= 0) { this.still.set(view.position, 0); this.still.set(view.quaternion, 3); this.still[7] = view.fov; }
    this.stillFor = Math.max(this.stillFor, seconds);
  }

  zoomTo({ target, duration = 0.5, easing = "easeOut", offset, hold = 0 }) {
    if (typeof target === "string" ? this.world.find(target) === null : !Number.isFinite(target?.x)) throw new Error("zoomTo needs a target: a place in the world or the id of a thing");
    this.zoom = { target: typeof target === "string" ? this.world.find(target) : target, offset, hold, long: Math.max(0.001, duration), ease: easingOf(easing), age: 0 };
  }

  lead(dt) {
    if (this.zoom !== null) this.near(dt);
    if (this.stillFor <= 0) return;
    this.stillFor -= dt;
    const { view } = this.world, { still } = this;
    for (let i = 0; i < 3; i++) view.position[i] = still[i];
    for (let i = 0; i < 4; i++) view.quaternion[i] = still[3 + i];
    view.fov = still[7];
  }

  near(dt) {
    const { world, zoom } = this, { view } = world, { position: p, quaternion: q } = view, { long, hold, target } = zoom;
    zoom.age += dt;
    if (zoom.age >= long * 2 + hold || target.alive === false) { this.zoom = null; return; }
    const k = zoom.age < long ? zoom.ease(zoom.age / long) : zoom.age < long + hold ? 1 : 1 - zoom.ease((zoom.age - long - hold) / long);
    let at = target;
    if (target.alive === true) { world.poseOf(target, POSE, true); at = { x: POSE[0], y: POSE[1] + 1, z: POSE[2] }; }
    const dx = p[0] - at.x, dy = p[1] - at.y, dz = p[2] - at.z, far = Math.hypot(dx, dy, dz) || 1, part = Math.min(1, NEAR_M / far);
    const eye = zoom.offset ? { x: at.x + (zoom.offset.x ?? 0), y: at.y + (zoom.offset.y ?? 0), z: at.z + (zoom.offset.z ?? 0) } : { x: at.x + dx * part, y: at.y + dy * part, z: at.z + dz * part };
    world.lookTurn(eye, at, ["yaw", "pitch"], null, AIM);
    p[0] += (eye.x - p[0]) * k; p[1] += (eye.y - p[1]) * k; p[2] += (eye.z - p[2]) * k;
    blended(q, 0, AIM, 0, k, q, 0);
  }

  sourceOf() {
    const { world } = this, player = world.localPlayer(), place = player === null ? null : world.placeRow(player.place);
    if (player?.data.camera) return player;
    if (place?.data.camera) return place;
    return world.root;
  }

  touched(row, path) {
    if (path === "camera" || row !== this.source) { this.stale = true; return; }
    if (this.row === null) return;
    const sub = path.slice(7), value = sub.split(".").reduce((v, k) => v?.[k], row.data.camera);
    if (sub.startsWith("behavior")) this.stale = true;
    else this.world.setPath(this.row, sub, plain(value));
  }

  refresh() {
    const { world } = this, player = world.localPlayer();
    if (player === null || (!this.stale && this.source === this.sourceOf())) return;
    this.stale = false;
    const source = this.sourceOf();
    let def;
    try { def = world.dress(source.data.camera ?? {}); } catch (error) { world.fault(error, { script: "world.config.yaml", hook: "camera" }); def = {}; }
    if (this.row !== null && this.source === source && same(this.def, def)) return;
    this.def = plain(def);
    const isNew = this.row === null || !same(this.row.data.behavior, def.behavior) || this.source !== source;
    this.source = source;
    if (!isNew) { for (const key of Object.keys(def)) if (key !== "state" && !same(this.row.data[key], def[key])) world.putRoot(this.row, key, plain(def[key])); return; }
    const kept = this.row?.data.state;
    if (this.row !== null) world.destroy(this.row.id, { force: true });
    const extra = [];
    for (const mod of Object.values(world.site.mods ?? {})) for (const one of mod.attach ?? []) if (one.target?.kind === "camera") extra.push(one.behavior);
    this.row = world.make({ ...plain(def), id: `camera/${world.clientId ?? "me"}`, state: { ...(kept?.yaw === undefined ? {} : { yaw: kept.yaw, pitch: kept.pitch }), ...plain(def.state ?? {}) } }, world.lot(player.place), { kind: "camera", local: true, extra });
    this.wrote = false;
    this.asked = null;
    world.life.birth();
  }

  face(yaw) {
    if (this.row === null) return;
    this.row.data.state ??= {};
    this.world.setPath(this.row, "state.yaw", yaw * RAD);
    this.world.setPath(this.row, "state.pitch", 0);
    this.world.view.yaw = yaw * RAD;
    this.world.view.pitch = 0;
  }

  target() {
    const { world } = this, player = world.localPlayer();
    if (player === null) return null;
    const seen = player.data.spectating ? world.named(player.data.spectating?.target ?? player.data.spectating?.id ?? player.data.spectating, player.place) : null;
    if (seen !== null && seen.alive) return seen;
    return player.controls !== null && player.controls.alive ? player.controls : player;
  }

  frame(dt) {
    const { world } = this;
    this.refresh();
    const { row } = this, target = this.target();
    if (row === null || target === null) return;
    if (row.place !== target.place) world.setPlace(row, world.lot(target.place));
    world.drawnMode = true;
    this.wrote = false;
    try {
      for (const mount of row.mounts) if (mount.born && !mount.asleep) { mount.ctx.dt = dt; mount.ctx.gapMs = dt * 1000; if (mount.module.update) world.life.call(mount, "update", dt); }
      for (const mount of row.mounts) if (mount.born && !mount.asleep && mount.module.lateUpdate) world.life.call(mount, "lateUpdate", dt);
      this.settle(target, dt);
    } finally {
      world.drawnMode = false;
    }
  }

  settle(target, dt) {
    const { world, row } = this, { view } = world, { data } = row, state = data.state ?? {}, mode = world.modeOf(row.place), isFlat = mode === "2d-side" || mode === "2d-top", isLook = data.orientation?.source === "look";
    const n = row.num * 3, m = row.num * 4, c = world.columns;
    if (!this.wrote && isFlat) {
      world.poseOf(target, POSE, true);
      const eye = mode === "2d-side" ? { x: POSE[0], y: POSE[1] + 1, z: 50 } : { x: POSE[0], y: 60, z: POSE[2] };
      world.putFeet(row, eye);
      world.putTurn(row, mode === "2d-side" ? { yaw: 0 } : { yaw: 0, pitch: -90 });
    } else if (!isFlat && (isLook || !this.wrote) && (!this.wrote || state.desiredDist !== undefined)) this.orbit(target, state, dt);
    for (let i = 0; i < 3; i++) view.position[i] = c.feet[n + i];
    for (let i = 0; i < 4; i++) view.quaternion[i] = c.turn[m + i];
    view.place = row.place;
    view.fov = data.fov ?? world.settingOf("fov") ?? 60;
    view.near = data.clip?.near ?? 0.1;
    view.far = data.clip?.far ?? 2000;
    view.projection = data.projection ?? (isFlat ? "orthographic" : "perspective");
    view.orthoSize = state.orthoSize ?? (mode === "2d-top" ? 20 : 12);
    view.orthoSqueeze = state.orthoSqueeze ?? 1;
    view.layers = data.layers ?? null;
    view.pixelSnap = data.pixelSnap ?? false;
    view.hidden = world.localPlayer()?.data.hidden ?? null;
    view.hidePlayer = data.hideLocalPlayer === true;
    view.faded = world.localPlayer()?.data.faded ?? null;
    const own = world.viewApi.camera;
    if (own) this.film(own);
  }

  orbit(target, state, dt) {
    const { world, row } = this, { view } = world, isLook = row.data.orientation?.source !== "script";
    world.poseOf(target, POSE, true);
    const yaw = isLook ? view.yaw : state.yaw ?? view.yaw, pitch = isLook ? view.pitch : state.pitch ?? view.pitch, side = state.lateralOffset ?? 0;
    const rx = Math.cos(yaw), rz = -Math.sin(yaw), px = POSE[0] + rx * side, py = POSE[1] + (state.heightOffset ?? 1.8), pz = POSE[2] + rz * side;
    const bx = Math.sin(yaw) * Math.cos(pitch), by = -Math.sin(pitch), bz = Math.cos(yaw) * Math.cos(pitch);
    let arm = state.desiredDist ?? 6;
    if (state.collisionDist !== undefined && state.collisionDist !== null) arm = Math.min(arm, state.collisionDist);
    else if (arm > 0) {
      const hit = world.ports.physics?.raycast?.(row.place, { x: px, y: py, z: pz }, { x: bx, y: by, z: bz }, { maxDistance: arm + 0.3, distance: arm + 0.3, ignoreSelf: true, minSize: 1, camera: true }, world.localPlayer()), free = hit ? Math.max(0.3, (hit.distance ?? arm) - 0.25) : arm;
      if (this.eye === null || free < this.eye) this.eye = free; else this.eye += (free - this.eye) * Math.min(1, dt * 6);
      arm = Math.min(arm, this.eye);
    }
    const x = px + bx * arm, y = py + by * arm, z = pz + bz * arm, ax = POSE[0] + rx * side, ay = POSE[1] + (state.lookOffsetY ?? 1.5), az = POSE[2] + rz * side;
    world.putFeet(row, { x, y, z });
    if (arm > 0.5 && !isLook) world.putTurn(row, { lookAt: { x: ax, y: ay, z: az }, include: ["yaw", "pitch"] });
    else world.putTurn(row, { yaw: yaw / RAD, pitch: pitch / RAD });
  }

  film(shot) {
    const { world } = this, { view } = world;
    if (shot.mirror || shot === "mirror") return;
    const parent = shot.parent ? world.find(shot.parent) : null;
    let eye = shot.eye ?? { x: 0, y: 0, z: 0 }, aim = shot.aim;
    if (parent !== null) {
      world.poseOf(parent, POSE, true);
      const put = (p) => { turned(POSE, 3, p.x, p.y, p.z, AHEAD); return { x: POSE[0] + AHEAD[0], y: POSE[1] + AHEAD[1], z: POSE[2] + AHEAD[2] }; };
      if (aim === undefined || aim === "forward") aim = put({ x: eye.x, y: eye.y, z: eye.z - 1 }); else if (typeof aim === "object") aim = put(aim);
      eye = put(eye);
    }
    if (typeof aim === "string") { const row = world.find(aim); if (row) { world.poseOf(row, POSE, true); aim = { x: POSE[0], y: POSE[1] + 1, z: POSE[2] }; } }
    view.position[0] = eye.x; view.position[1] = eye.y; view.position[2] = eye.z;
    if (aim && typeof aim === "object") world.lookTurn(eye, aim, ["yaw", "pitch"], null, view.quaternion);
    if (shot.fov !== undefined) view.fov = shot.fov;
    if (shot.projection !== undefined) view.projection = shot.projection;
    if (shot.orthoSize !== undefined) view.orthoSize = shot.orthoSize;
    if (shot.layers !== undefined) view.layers = shot.layers;
  }

  look() { return this.world.view.began ? { yaw: this.world.view.yaw, pitch: this.world.view.pitch } : undefined; }

  euler() { const q = this.world.view.quaternion; return quatToEuler(q[0], q[1], q[2], q[3]); }
}

export const isRow = (v) => v?.[ROW] !== undefined;
