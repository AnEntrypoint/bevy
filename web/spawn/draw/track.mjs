import * as memory from "../core/memory.mjs";

const HAS = Symbol("there"), MARK = "\u0000";
const isRaw = (v) => typeof v === "function" || ArrayBuffer.isView(v) || Array.isArray(v) || v instanceof Map || v instanceof Set || Object.getPrototypeOf(v) === Object.prototype || Object.getPrototypeOf(v) === null;
const tokenOf = (v) => (v === undefined || v === null || (typeof v !== "object" && typeof v !== "function") || isRaw(v) ? v : HAS);
const isOpen = (v) => v !== null && typeof v === "object" && !isRaw(v);
const wrapped = new WeakSet();

export class Track {
  constructor() { this.root = { path: null, to: null, entry: null }; this.props = new Set(); this.isForeign = false; this.isLoose = false; this.record = []; this.seen = new Set(); this.reached = new Map(); this.held = []; this.reads = (thing, name, value) => this.read(thing, name, value); }

  begin(thing) { this.record = []; this.seen.clear(); this.reached.clear(); this.reached.set(thing, []); this.held.push(memory.lens.on); memory.lens.on = this.reads; }

  stop() { memory.lens.on = this.held.pop() ?? null; }

  read(thing, name, value) {
    const prop = memory.byName.get(name); if (!prop && memory.folderOf(value) !== null) return value;
    const from = this.reached.get(thing) ?? [thing], path = [...from, name];
    if (prop) this.props.add(prop); else this.isLoose = true; if (from.length > 0) this.isForeign = true;
    return this.note(path, value);
  }

  note(path, value) {
    const name = path.join(MARK); if (!this.seen.has(name)) { this.seen.add(name); this.record.push([path, tokenOf(value)]); }
    if (typeof value === "number") { if (memory.rowOf(value) !== 0 && !this.reached.has(value)) this.reached.set(value, path); return value; }
    return isOpen(value) && !wrapped.has(value) ? this.wrap(value, path) : value;
  }

  wrap(target, path) {
    const track = this, proxy = new Proxy(target, {
      get(_, key) {
        const v = target[key];
        if (typeof v === "function") return v.bind(proxy);
        return typeof key !== "string" || key.startsWith("__") || wrapped.has(v) ? v : track.note([...path, key], v);
      },
      has(_, key) { if (typeof key === "string") track.note([...path, key], target[key]); return key in target; },
      set(_, key, value) { target[key] = value; return true; },
    });
    wrapped.add(proxy); return proxy;
  }

  end(entry) {
    let node = this.root;
    for (const [path, value] of this.record) {
      if (node.path === null) { node.path = path; node.to = new Map(); }
      else if (node.path.join(MARK) !== path.join(MARK)) { this.root = { path: null, to: null, entry: null }; return this.end(entry); }
      let next = node.to.get(value); if (!next) node.to.set(value, (next = { path: null, to: null, entry: null })); node = next;
    }
    const had = node.entry; node.entry = entry; entry.leaf = node; return had;
  }

  find(thing) {
    let node = this.root;
    while (node.path !== null) { let v = thing; for (const key of node.path) { if (typeof key === "number") { v = key; continue; } if (v === undefined || v === null) break; v = v[key]; } const next = node.to.get(tokenOf(v)); if (!next) return null; node = next; }
    return node.entry;
  }
}
