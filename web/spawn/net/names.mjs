import { Link } from './link.mjs';

export class DiskNames {
  constructor(replica, list = []) {
    this.replica = replica;
    this.whole = true;
    this.host = true;
    this.nameList = [];
    this.places = new Map();
    this.namesHeard = list;
    this.states = { sets: [], rough: [], roughs: [] };
  }

  state() {
    return this.states;
  }

  author(number) {
    if (number === 0) return 0;
    let at = this.places.get(number);
    if (at === undefined) {
      at = this.nameList.push(number) - 1;
      this.places.set(number, at);
    }
    return at + 1;
  }
}

for (const name of ['authorAt', 'putThing', 'putId', 'takeThing']) DiskNames.prototype[name] = Link.prototype[name];
