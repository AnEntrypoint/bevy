export const run = { rule: 2, add: 0, thing: null, dt: 0 };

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
