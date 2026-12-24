import { ROW, isMap, twoOf } from "./value.mjs";

const LIVE = new Set(["feetPosition", "worldFeetPosition", "rotation", "worldRotation", "yaw", "velocity", "angularVelocity", "bounds", "view", "env", "measure", "liquid", "lifetime", "latencyMs", "audio"]);

export class Seen {
  constructor(world) {
    this.world = world;
    this.rows = [];
    this.paths = [];
    this.count = 0;
    this.lists = false;
    this.clock = false;
    this.at = 0;
    this.last = null;
    this.lastPath = "";
  }

  begin() { this.count = 0; this.lists = false; this.clock = false; this.last = null; this.at = this.world.stamp; }

  note(row, path) {
    if (LIVE.has(path)) { this.clock = true; return; }
    const dot = path.indexOf(".");
    if (dot < 0 && isMap(row.data[path])) return;
    const two = dot < 0 ? path : twoOf(path);
    if (row === this.last && two === this.lastPath) return;
    this.last = row;
    this.lastPath = two;
    for (let i = 0; i < this.count; i++) if (this.rows[i] === row && this.paths[i] === two) return;
    this.rows[this.count] = row;
    this.paths[this.count++] = two;
  }

  whole(row, path) {
    this.rows[this.count] = row;
    this.paths[this.count++] = twoOf(path);
  }

  moved() {
    if (this.lists && this.world.listStamp > this.at) return true;
    for (let i = 0; i < this.count; i++) {
      const row = this.rows[i];
      if (!row.alive || (row.stamps?.get(this.paths[i]) ?? 0) > this.at) return true;
    }
    return false;
  }
}

export const rowOf = (thing) => (thing === null || thing === undefined ? null : thing[ROW] ?? null);
