const quiet = 20;

export class Faults {
  constructor(site) {
    this.site = site;
    this.paths = null;
    this.all = new Map();
    this.sinks = new Set();
    this.tick = 0;
  }

  place(error, script) {
    const lines = String(error?.stack ?? "").split("\n");
    this.paths ??= Object.keys(this.site.scripts).sort((a, b) => b.length - a.length);
    for (const line of lines) {
      const m = /([^\s()]+?):(\d+):(\d+)\)?$/.exec(line.trim());
      if (!m) continue;
      const file = m[1].split("?")[0], path = script && file.endsWith(`/${script}`) ? script : this.paths.find((p) => file.endsWith(`/${p}`));
      if (path !== undefined) return { script: path, line: +m[2], column: +m[3] };
    }
    return { script: script ?? null, line: null, column: null };
  }

  tell(given, where = {}) {
    const error = given?.error ?? given, its = { ...where, ...(given?.error !== undefined || (given?.message !== undefined && given?.script !== undefined) ? given : {}) }, at = its.line ? its : this.place(error, its.script);
    const message = String(error?.message ?? error), key = `${at.script}:${at.line}:${its.hook}:${message}`;
    let fault = this.all.get(key);
    if (fault === undefined) {
      if (this.all.size > 500) this.all.clear();
      fault = { script: at.script ?? its.script ?? null, hook: its.hook ?? null, line: at.line ?? null, column: at.column ?? null, message, rowId: its.rowId ?? null, count: 0, tick: this.tick };
      this.all.set(key, fault);
    }
    fault.count++;
    fault.tick = this.tick;
    if (fault.count === 1 || fault.count % (quiet * 50) === 0) {
      console.error(`[${fault.script}${fault.line ? `:${fault.line}` : ""}] ${fault.hook ?? ""}${fault.rowId ? ` of ${fault.rowId}` : ""}: ${message}${fault.count > 1 ? ` (${fault.count} times)` : ""}`);
      for (const sink of this.sinks) sink(fault);
    }
    return fault;
  }
}
