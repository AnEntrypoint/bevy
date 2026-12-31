export const run = { rule: 2, add: 0, thing: null, dt: 0 };

const rest = () => {
  run.rule = 2;
  run.add = 0;
  run.thing = null;
};

export const held = () => ({ rule: run.rule, thing: run.thing });

export function caught(value, rule, thing) {
  const wait = Promise.resolve(value).then((ok) => ({ ok }), (error) => ({ error, failed: true }));
  if (rule !== undefined) {
    run.rule = rule;
    run.thing = thing;
  }
  return wait;
}

export function woke(context, got) {
  run.rule = context.rule;
  run.thing = context.thing;
  run.add = 0;
  queueMicrotask(rest);
  if (got.failed) throw got.error;
  return got.ok;
}

export function adds(value) {
  run.add = 1;
  return value;
}

export function law(value) {
  run.add = 2;
  return value;
}

export const top = { path: '', turn: 0 };

export class Site {
  constructor(path, line, n) {
    this.path = path;
    this.line = line;
    this.n = n;
    this.asked = null;
    this.others = null;
    this.listed = false;
  }

  toString() {
    return `${this.path}:${this.line}`;
  }
}

export function site(path, line, n) {
  if (top.path !== path) {
    top.path = path;
    top.turn = 0;
  }
  return new Site(path, line, n);
}
