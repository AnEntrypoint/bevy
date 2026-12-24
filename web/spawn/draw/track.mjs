import * as memory from "../core/memory.mjs";

const HAS = Symbol("there"), MARK = "\u0000";
const isRaw = (v) => typeof v === "function" || ArrayBuffer.isView(v) || Array.isArray(v) || v instanceof Map || v instanceof Set || Object.getPrototypeOf(v) === Object.prototype || Object.getPrototypeOf(v) === null;
const tokenOf = (v) => (v === undefined || v === null || (typeof v !== "object" && typeof v !== "function") || isRaw(v) ? v : HAS);
const isOpen = (v) => v !== null && typeof v === "object" && !isRaw(v);
const wrapped = new WeakSet(), NONE = [];
const sharedOf = (a, b) => { let n = 0; while (n < a.length && n < b.length && a[n] === b[n]) n++; return n; };

export class Readers {
  constructor() { this.of = new Map(); this.by = new Map(); this.met = new Set(); }
  says(row) {
    const { met } = this, was = this.of.get(row); met.delete(row); if (was && was.size === met.size && [...met].every((one) => was.has(one))) { met.clear(); return; }
    this.forgets(row); if (met.size === 0) return; this.of.set(row, met); this.met = new Set();
    for (const one of met) { let its = this.by.get(one); if (!its) this.by.set(one, (its = new Set())); its.add(row); }
  }
  forgets(row) { const was = this.of.get(row); if (!was) return; this.of.delete(row); for (const one of was) { const its = this.by.get(one); its.delete(row); if (its.size === 0) this.by.delete(one); } }
}

export class Track {
  constructor() { this.root = { path: null, to: null, entry: null }; this.props = new Set(); this.isForeign = false; this.isLoose = false; this.record = []; this.seen = new Set(); this.reached = new Map(); this.held = []; this.reads = (thing, name, value) => this.read(thing, name, value); }

  begin(thing) { this.record = []; this.seen.clear(); this.reached.clear(); this.reached.set(thing, []); this.held.push(memory.lens.on); memory.lens.on = this.reads; }

  stop() { memory.lens.on = this.held.pop() ?? null; }

  read(thing, name, value) {
    const prop = memory.byName.get(name); if (!prop && memory.folderOf(value) !== null) return value;
    if (value === undefined && !this.reached.has(thing) && (!prop || (memory.rowOf(thing) === 0 && memory.isSpent(thing)))) return value;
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

  said(say) {
    const numbers = new Set(), out = [];
    for (const [path, value] of this.record) {
      if (typeof path[0] === "number") return null; for (let n = 1; n < path.length; n++) if (numbers.has(path.slice(0, n).join(MARK))) return null;
      if (typeof value === "number") numbers.add(path.join(MARK)); const word = value === HAS ? "is" : say(value); if (word === null) return null; out.push([path, word]);
    }
    return out;
  }

  follow(thing, tree, say) {
    let node = tree; while (node?.path) { let v = thing; for (const key of node.path) { if (v === undefined || v === null) break; v = v[key]; } const token = tokenOf(v); node = node.to.get(token === HAS ? "is" : say(token)); } return node?.name;
  }

  end(entry) {
    let node = this.root, last = NONE;
    for (const [path, value] of this.record) {
      if (node.path === null) { node.path = path; node.to = new Map(); node.shared = sharedOf(last, path); }
      else if (node.path.join(MARK) !== path.join(MARK)) { this.root = { path: null, to: null, entry: null }; return this.end(entry); }
      let next = node.to.get(value); if (!next) node.to.set(value, (next = { path: null, to: null, entry: null })); node = next; last = path;
    }
    const had = node.entry; node.entry = entry; entry.leaf = node; return had;
  }

  find(thing, met = null) {
    let node = this.root; const at = [];
    while (node.path !== null) {
      const { path, shared } = node; let v = shared > 0 ? at[shared - 1] : thing;
      for (let k = shared; k < path.length; k++) { const key = path[k]; if (typeof key === "number") v = key; else if (v !== undefined && v !== null) v = v[key]; at[k] = v; if (met !== null && typeof v === "number") { const row = memory.rowOf(v); if (row !== 0) met.add(row); } }
      const next = node.to.get(tokenOf(v)); if (!next) return null; node = next;
    }
    return node.entry;
  }
}
