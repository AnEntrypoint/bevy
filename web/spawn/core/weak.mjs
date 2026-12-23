import { isNamed, isSpent } from './memory.mjs';

const { WeakMap: Weak, WeakRef: Ref, WeakSet: Bag } = globalThis;
const LEAST = 1024;

class Named {
  constructor() {
    this.values = new Map();
    this.most = LEAST;
  }

  set(thing, value) {
    if (!isNamed(thing) && !this.values.has(thing)) throw new TypeError(`${thing} is no thing: a weak list takes things and objects`);
    this.values.set(thing, value);
    if (this.values.size <= this.most) return;
    for (const key of this.values.keys()) if (isSpent(key)) this.values.delete(key);
    this.most = Math.max(LEAST, this.values.size * 2);
  }
}

export class WeakMap extends Weak {
  #things = null;

  constructor(entries) {
    super();
    if (entries !== null && entries !== undefined) for (const [key, value] of entries) this.set(key, value);
  }

  get(key) { return typeof key === 'number' ? this.#things?.values.get(key) : super.get(key); }
  has(key) { return typeof key === 'number' ? this.#things !== null && this.#things.values.has(key) : super.has(key); }
  delete(key) { return typeof key === 'number' ? this.#things !== null && this.#things.values.delete(key) : super.delete(key); }

  set(key, value) {
    if (typeof key !== 'number') return super.set(key, value);
    (this.#things ??= new Named()).set(key, value);
    return this;
  }
}

export class WeakSet extends Bag {
  #things = null;

  constructor(values) {
    super();
    if (values !== null && values !== undefined) for (const value of values) this.add(value);
  }

  has(value) { return typeof value === 'number' ? this.#things !== null && this.#things.values.has(value) : super.has(value); }
  delete(value) { return typeof value === 'number' ? this.#things !== null && this.#things.values.delete(value) : super.delete(value); }

  add(value) {
    if (typeof value !== 'number') return super.add(value);
    (this.#things ??= new Named()).set(value, true);
    return this;
  }
}

export class WeakRef {
  #to;

  constructor(to) {
    if (typeof to === 'number' && !isNamed(to)) throw new TypeError(`${to} is no thing: a weak reference takes things and objects`);
    this.#to = typeof to === 'number' ? to : new Ref(to);
  }

  deref() {
    if (typeof this.#to !== 'number') return this.#to.deref();
    return isNamed(this.#to) ? this.#to : undefined;
  }
}
