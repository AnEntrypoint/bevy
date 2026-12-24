import { plain, same, valueAt } from "./value.mjs";
import { expand } from "../read/shape.mjs";

const POSED = new Set(["scale", "parent", "place", "lifetime"]);
const isShared = (row) => !row.local && row.kind !== "camera";

export function valueOf(world, row, path) {
  if (path === "scale") { const s = world.columns.size, o = row.num * 3; return { x: s[o], y: s[o + 1], z: s[o + 2] }; }
  if (path === "parent") return row.parent?.id ?? null;
  if (path === "place") return row.place;
  if (path === "lifetime") return row.dieAt === Infinity ? undefined : row.dieAt;
  return valueAt(row.data, path);
}

export function recordOf(world, row) {
  const c = world.columns, o = row.num * 3, q = row.num * 4, v3 = (a) => ({ x: a[o], y: a[o + 1], z: a[o + 2] });
  const { "~template": template, ...spec } = plain(row.data);
  if (template !== undefined) spec["~template"] = template;
  spec.place = row.place;
  spec.parent = row.parent?.id ?? null;
  if (row.placed) spec.feetPosition = v3(c.feet);
  spec.rotation = { x: c.turn[q], y: c.turn[q + 1], z: c.turn[q + 2], w: c.turn[q + 3] };
  spec.scale = v3(c.size);
  spec.velocity = v3(c.velocity);
  if (row.dieAt !== Infinity) spec.dieAt = row.dieAt;
  return { op: "spawn", id: row.id, spec };
}

const poseRecord = (world, row) => {
  const c = world.columns, o = row.num * 3, q = row.num * 4;
  return { op: "pose", id: row.id, feet: [...c.feet.subarray(o, o + 3)], turn: [...c.turn.subarray(q, q + 4)], velocity: [...c.velocity.subarray(o, o + 3)], spin: [...c.spin.subarray(o, o + 3)] };
};

function edits(world, row, id, out, keep = null) {
  if (row.edits === null) return;
  const paths = [...row.edits].filter((p) => keep === null || keep(p)).sort();
  let last = null;
  for (const path of paths) {
    if (last !== null && path.startsWith(`${last}.`)) continue;
    last = path;
    const value = valueOf(world, row, path);
    out.push({ op: "set", id, path, value: value === undefined ? undefined : plain(value) });
  }
}

export function snapshot(world, keeps = null) {
  const out = [], root = keeps === null ? null : (p) => p === "state" || p.startsWith("state.") || p.startsWith("~places");
  edits(world, world.root, "@world", out, root);
  for (const lot of world.lots.values()) {
    if (keeps !== null && !keeps(lot)) continue;
    edits(world, lot.row, `@place/${lot.row.id}`, out);
    for (const id of lot.gone) out.push({ op: "destroy", id });
  }
  const rows = [...world.byId.values()].filter((row) => (row.kind === "object") && isShared(row) && (keeps === null || keeps(world.lotOf(row)))).sort((a, b) => a.serial - b.serial), done = new Set();
  const put = (row) => {
    if (done.has(row)) return;
    done.add(row);
    if (row.parent !== null && row.parent.kind === "object") put(row.parent);
    if (!row.laid) { out.push(recordOf(world, row)); return; }
    edits(world, row, row.id, out);
    if (row.poseEdited) out.push(poseRecord(world, row));
  };
  for (const row of rows) put(row);
  return out;
}

const isPassing = (world, { id, path }) => { const name = /^fields\.([^.]+)/.exec(path ?? "")?.[1]; return name !== undefined && world.row(id)?.data.fieldConfig?.[name]?.retention === "session"; };

export function save(world) {
  const lives = (lot) => (lot.row.data.persistence ?? "persistent") === "persistent", players = {};
  for (const row of world.playerRows(null)) if (row.account?.userId) players[row.account.userId] = plain(row.data.state ?? {});
  return { records: snapshot(world, lives).map((r) => (r.spec === undefined ? r : { ...r, spec: { ...r.spec, "~timers": undefined, "~born": undefined } })).filter((r) => !r.path?.startsWith("~timers") && r.path !== "~born" && !isPassing(world, r)), players: { ...world.savedPlayers, ...players } };
}

export function restore(world, kept) {
  if (!kept) return;
  world.savedPlayers = kept.players ?? {};
  apply(world, kept.records ?? []);
}

export function reset(world) {
  const own = world.localPlayer(), holds = (row) => { for (let p = row; p !== null; p = p.parent) if (p === own && own !== null) return true; return false; };
  for (const lot of world.lots.values()) {
    const file = new Map(world.fileRows(lot.row.id).map((spec) => [spec.id, spec]));
    for (const row of [...lot.rows]) {
      if (!row.alive || row.kind === "player" || row.kind === "camera" || row.local || holds(row)) continue;
      if (!file.has(row.id) || row.edits !== null || row.poseEdited) world.destroy(row.id, { force: true, silent: true });
    }
    lot.gone.clear();
    for (const [id, spec] of file) if (world.row(id) === null) world.make(spec, lot, { laid: true });
    revert(world, lot.row);
  }
  revert(world, world.root);
}

function revert(world, row) {
  for (const path of row.edits ?? []) {
    const root = path.split(".")[0];
    world.putRoot(row, root, plain(row.authored?.[root]));
  }
  row.edits = null;
}

function replace(world, row, spec) {
  const { feetPosition, rotation, scale, velocity, parent, place, dieAt, lifetime, children, id, ...data } = spec;
  for (const key of Object.keys(row.data)) if (!(key in data)) world.putRoot(row, key, undefined);
  for (const key of Object.keys(data)) if (!same(row.data[key], data[key])) world.putRoot(row, key, data[key]);
  if (place !== undefined && place !== row.place) world.setPlace(row, world.layPlace(place));
  if (parent !== undefined) { const to = parent === null ? null : world.row(parent); if (to !== row.parent) world.hang(row, to); }
  if (feetPosition !== undefined) world.putFeet(row, feetPosition, true);
  if (rotation !== undefined) world.putTurn(row, rotation);
  if (scale !== undefined) world.putSize(row, scale);
  if (velocity !== undefined) world.askVelocity(row, velocity);
}

export function apply(world, records) {
  world.flush();
  world.applying = true;
  try {
    for (const record of records) try { one(world, record); } catch (error) { world.fault(error, { script: null, hook: `apply ${record.op}`, rowId: record.id }); }
  } finally {
    world.applying = false;
  }
  world.flush(true);
}

function one(world, { op, id, spec, path, value, feet, turn, velocity, spin }) {
  if (op === "reset") { reset(world); return; }
  if (op === "spawn") {
    const old = world.row(id);
    if (old !== null) { replace(world, old, spec); return; }
    const lot = world.layPlace(spec.place ?? world.defaultPlace);
    const again = world.row(id);
    if (again !== null) { replace(world, again, spec); return; }
    if (spec.children) for (const row of expand({ ...spec, id }, (p) => world.scripts.need(p))) world.make(row, lot, {});
    else world.make({ ...spec, id }, lot, {});
    lot.gone.delete(id);
    return;
  }
  let row = world.row(id);
  if (row === null && op !== "destroy") { const name = world.placeOfFileRow(id); if (name !== null) { world.layPlace(name); row = world.row(id); } }
  if (op === "destroy") {
    if (row === null) { const name = world.placeOfFileRow(id); if (name !== null) world.layPlace(name); }
    world.destroy(id, { force: true, silent: true });
    return;
  }
  if (row === null) return;
  if (op === "set") {
    if (!POSED.has(path)) { world.setPath(row, path, value === undefined ? undefined : plain(value)); return; }
    if (path === "scale") world.putSize(row, value ?? 1);
    else if (path === "parent") world.hang(row, value === null || value === undefined ? null : world.row(value));
    else if (path === "place") world.setPlace(row, world.layPlace(value));
    else world.dieAt(row, value ?? Infinity);
    return;
  }
  if (op === "pose") {
    if (feet) world.placeFeet(row, feet[0], feet[1], feet[2]);
    if (turn) world.placeTurn(row, turn[0], turn[1], turn[2], turn[3]);
    if (velocity || spin) world.spun(row, ...(velocity ?? [0, 0, 0]), ...(spin ?? [0, 0, 0]));
    return;
  }
  throw new Error(`no record of kind ${op}`);
}
