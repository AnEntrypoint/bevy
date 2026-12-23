const pages = [];

export function seat(memory) {
  memory.state.age = (pages.length * 97) % 8000;
  pages.push(memory);
}

const holderOf = (thing) => pages.find((memory) => memory.rowOf(thing) !== 0);

export function share() {
  for (const name of new Set(pages.flatMap((memory) => [...memory.worn.keys()]))) {
    Object.defineProperty(Number.prototype, name, {
      configurable: true,
      get() {
        const memory = holderOf(this);
        if (memory !== undefined) return memory.worn.get(name)?.get.call(this);
        for (const other of pages) {
          const value = other.worn.get(name)?.get.call(this);
          if (value !== undefined) return value;
        }
        return undefined;
      },
      set(value) { (holderOf(this) ?? pages.at(-1)).worn.get(name).set.call(this, value); },
    });
    Object.getOwnPropertyDescriptor(Number.prototype, name).get.isField = true;
  }
}
