const Native = globalThis.Date;

export const zone = { ours: false };

export class Date extends Native {
  constructor(...given) {
    if (given.length > 1 && !zone.ours) {
      const [year, month, day = 1, hour = 0, minute = 0, second = 0, ms = 0] = given;
      super(Native.UTC(year, month, day, hour, minute, second, ms));
    } else if (given.length === 1 && typeof given[0] === 'string' && !zone.ours) super(Date.parse(given[0]));
    else super(...given);
  }

  static parse(text) {
    const at = Native.parse(text);
    if (zone.ours || /(?:Z|[+-]\d\d:?\d\d|GMT.*|UTC)\s*$/i.test(text) || /^\s*[+-]?\d{4,6}(?:-\d\d(?:-\d\d)?)?\s*$/.test(text)) return at;
    return at - new Native(at).getTimezoneOffset() * 60000;
  }

  getTimezoneOffset() {
    return zone.ours ? super.getTimezoneOffset() : 0;
  }

  toString() {
    return zone.ours ? super.toString() : `${this.toDateString()} ${this.toTimeString()}`;
  }

  toDateString() {
    return zone.ours ? super.toDateString() : super.toUTCString().replace(/^(\w+), (\d+) (\w+) (-?\d+).*$/, '$1 $3 $2 $4');
  }

  toTimeString() {
    return zone.ours ? super.toTimeString() : `${super.toISOString().slice(-13, -5)} GMT+0000 (Coordinated Universal Time)`;
  }

  toLocaleString(where, how) {
    return super.toLocaleString(where, zone.ours ? how : { timeZone: 'UTC', ...how });
  }

  toLocaleDateString(where, how) {
    return super.toLocaleDateString(where, zone.ours ? how : { timeZone: 'UTC', ...how });
  }

  toLocaleTimeString(where, how) {
    return super.toLocaleTimeString(where, zone.ours ? how : { timeZone: 'UTC', ...how });
  }

  [Symbol.toPrimitive](hint) {
    return hint === 'number' ? this.getTime() : this.toString();
  }
}

for (const part of ['FullYear', 'Month', 'Date', 'Day', 'Hours', 'Minutes', 'Seconds', 'Milliseconds']) {
  for (const way of ['get', 'set']) {
    const own = Native.prototype[way + part];
    const utc = Native.prototype[`${way}UTC${part}`];
    if (own === undefined) continue;
    Object.defineProperty(Date.prototype, way + part, { configurable: true, writable: true, value(...given) { return (zone.ours ? own : utc).apply(this, given); } });
  }
}
