import { randomId } from './bytes.mjs';
import { PACKET } from './link.mjs';
import { NOTE_TALK } from './replica.mjs';

const VERSION = 1;
const CONTROL = 0x7b;
const SILENT_HOST_MS = 8000;
const SILENT_GUEST_MS = 20000;
const AWAY_AFTER_MS = 4000;
const ADOPT_AFTER_MS = 12000;
const ASK_EVERY_MS = 3000;
const NEXT_IN_LINE_MS = 3500;
const LOST_ALONE_MS = 20000;
const HANDOVER_EVERY_MS = 5000;
const FAULTS_MAX = 3;
const NOBODY_HERE_MS = 8000;
const ARRIVES_WITHIN_MS = 15000;
const UP_TOTAL = 600000;
const UP_LIMIT = 200000;
const FAR_OFF_MS = 400;
const HOME_TERM = 1;
const PROVISIONAL_STEP = 1 / 1024;
const PLACE_WITHIN_MS = 60000;
const PLACE_EVERY_MS = 5000;
const PLACE_GAIN_MS = 30;
const UNRANKED_MS = 1e9;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

const better = (a, b) => (a.term !== b.term ? a.term > b.term : a.since !== b.since ? a.since < b.since : a.number < b.number);

export class Session {
  constructor({ replica, players, transport, build, term, since, world, maxPlayers = 0, arriving = false, settles = false, events }) {
    Object.assign(this, { replica, players, transport, build, term, since, world, maxPlayers, arriving, settles, events });
    this.number = replica.number;
    this.peers = new Map();
    this.hosting = true;
    this.host = null;
    this.wanted = null;
    this.askedAt = -Infinity;
    this.line = [];
    this.lineAt = Infinity;
    this.lostAt = Infinity;
    this.leaving = new Map();
    this.hidden = false;
    this.heir = null;
    this.handedAt = -Infinity;
    this.isPlaced = false;
    this.placeUntil = null;
    this.placeAt = -Infinity;
    this.seenBetter = this.moveTo = null;
    this.shared = new Map();
    this.profile = { name: '', guest: true, person: undefined };
    this.trouble = null;
    this.removed = new Set();
    this.whoDue = false;
    this.spectating = false;
    this.beganAt = this.openAt = this.owedAt = null;
    this.joins = null;
    replica.onNote = (link, kind, bytes) => this.hearNote(link, kind, bytes);
  }

  control(peer, message) {
    return this.transport.sendTo(peer, encoder.encode(JSON.stringify(message)));
  }

  everyone(message) {
    for (const peer of this.peers.keys()) this.control(peer, message);
  }

  hello() {
    const me = this.players.byNumber.get(this.number);
    return { t: 'hello', v: VERSION, build: this.build, shape: this.replica.fingerprint, number: this.number, id: me.id, maker: this.replica.maker, hosting: this.hosting, term: this.term, since: this.since, hidden: this.hidden, ...this.card() };
  }

  card() {
    return { name: this.profile.name, guest: this.profile.guest, spectating: this.spectating };
  }

  update(now) {
    for (const [peer, open] of this.transport.takeChanges()) {
      if (open) this.meet(peer);
      else this.part(peer, now);
    }
    for (const [peer, bytes] of this.transport.drain()) this.hear(peer, bytes, now);
    if (this.hosting) this.tend(now);
    else this.follow(now);
    if (this.whoDue) this.tellWho();
    if (this.arriving) {
      this.owe(now);
      this.arrive(now);
    }
    if (this.settles) this.settle(now);
  }

  owe(now) {
    const { replica } = this;
    if (!this.hosting && this.owedAt !== null) replica.debt += ((now - this.owedAt) * 60 * replica.memory.scale()) / 1000;
    this.owedAt = now;
  }

  settle(now) {
    if (this.transport.wire) this.openAt ??= now;
    if (this.hosting && (this.openAt === null || this.wanted !== null || now - this.openAt < NOBODY_HERE_MS)) return;
    this.settles = false;
    if (!this.hosting || this.term >= HOME_TERM) return;
    this.term = HOME_TERM;
    this.everyone(this.hello());
  }

  arrive(now) {
    this.beganAt ??= now;
    if (this.transport.wire) this.openAt ??= now;
    const nobody = this.hosting && this.wanted === null && this.openAt !== null && now - this.openAt > NOBODY_HERE_MS;
    if (nobody || this.transport.failure || this.trouble !== null || now - this.beganAt > ARRIVES_WITHIN_MS) this.arrived();
  }

  arrived() {
    this.arriving = false;
    this.joins?.();
    this.joins = null;
  }

  meet(peer) {
    this.peers.set(peer, { peer, hello: null, link: null, faults: 0, person: undefined });
    this.control(peer, this.hello());
  }

  part(peer, now) {
    const its = this.peers.get(peer);
    if (!its) return;
    this.peers.delete(peer);
    if (its.link) this.unlink(its, now, its.bye ? 0 : AWAY_AFTER_MS);
    if (this.host === peer) this.lose(now, its.next);
    if (this.wanted === peer) this.wanted = null;
  }

  unlink(its, now, wait) {
    this.replica.links.delete(its.link);
    its.link = null;
    if (!its.hello || !this.hosting) return;
    this.leaving.set(its.hello.number, now + wait);
  }

  hear(peer, bytes, now) {
    const its = this.peers.get(peer);
    if (!its || bytes.length === 0) return;
    if (bytes[0] === PACKET) {
      this.hearPacket(its, bytes, now);
      return;
    }
    if (bytes[0] !== CONTROL) return;
    let message;
    try {
      message = JSON.parse(decoder.decode(bytes));
    } catch {
      return;
    }
    this.hearControl(its, message, now);
  }

  hearPacket(its, bytes, now) {
    const link = this.hosting ? its.link : its.peer === this.host ? this.replica.up : null;
    if (!link || new DataView(bytes.buffer, bytes.byteOffset).getUint32(1, true) !== link.epoch) return;
    try {
      link.hear(bytes, now);
    } catch (error) {
      its.faults += 1;
      const trouble = `a packet could not be read: ${error.message}`;
      if (this.trouble !== trouble) console.error(trouble, error);
      this.trouble = trouble;
      if (this.hosting) {
        if (its.faults >= FAULTS_MAX) this.welcome(its, now, false);
      } else {
        this.ask(its, now, false);
      }
    }
  }

  hearControl(its, message, now) {
    const { peer } = its;
    if (message.t === 'hello') this.hearHello(its, message, now);
    else if (!its.hello) return;
    else if (message.t === 'join') this.hearJoin(its, message, now);
    else if (message.t === 'welcome' && (peer === this.wanted || peer === this.host)) this.hearWelcome(its, message, now);
    else if (message.t === 'full' && peer === this.wanted) this.events.full(message.room);
    else if (message.t === 'removed') this.events.removed();
    else if (message.t === 'who' && peer === this.host) this.hearWho(message);
    else if (message.t === 'notes' && peer === this.host) for (const told of message.list) this.events.note?.(told);
    else if (message.t === 'told' && peer === this.host && message.epoch === this.replica.up?.epoch) this.arrived();
    else if (message.t === 'card') this.hearCard(its, message);
    else if (message.t === 'bye') this.hearBye(its, message, now);
    else if (message.t === 'take' && peer === this.host) this.takeOver(now, false);
    else if (message.t === 'reset' && its.link) this.reset(now);
  }

  hearHello(its, message, now) {
    if (message.v !== VERSION || message.build !== this.build || message.shape !== this.replica.fingerprint) {
      this.trouble = 'another player runs a different build of this game';
      this.events.otherBuild(message.build);
      return;
    }
    its.hello = message;
    if (this.host === its.peer && message.hosting) this.term = message.term;
    if (message.maker) this.replica.makers?.set(message.maker, message.number);
    if (its.link) this.whoDue = true;
    if (this.host === its.peer && !message.hosting) {
      this.lose(now, null);
      return;
    }
    this.choose(now);
  }

  rivals() {
    return [...this.peers.values()].filter((its) => its.hello?.hosting && its.hello.number !== this.number);
  }

  choose(now) {
    let best = this.hosting ? { term: this.term, since: this.since, number: this.number } : this.host !== null ? this.peers.get(this.host)?.hello ?? null : null;
    let to = null;
    for (const its of this.rivals()) {
      if (best !== null && !better(its.hello, best)) continue;
      if (its.peer === this.host) continue;
      best = its.hello;
      to = its;
    }
    if (to !== null && to.peer !== this.wanted) this.ask(to, now, true);
  }

  ask(its, now, resume) {
    this.wanted = its.peer;
    this.askedAt = now;
    this.resumes = resume;
    this.control(its.peer, { t: 'join', at: now, world: resume ? this.world : 0, person: this.profile.person, ...this.card() });
  }

  hearJoin(its, message, now) {
    if (!this.hosting) return;
    const { number } = its.hello;
    if (this.removed.has(number)) {
      this.control(its.peer, { t: 'removed' });
      return;
    }
    const seated = [...this.peers.values()].filter((other) => other.link && !other.hello.spectating && other.hello.number !== number).length + (this.spectating ? 0 : 1);
    if (this.maxPlayers > 0 && seated >= this.maxPlayers && !message.spectating) {
      this.control(its.peer, { t: 'full', room: this.events.nextRoom() });
      return;
    }
    for (const other of this.peers.values()) {
      if (other === its || other.hello?.number !== number || !other.link) continue;
      this.replica.links.delete(other.link);
      other.link = null;
      this.replica.away(number);
    }
    its.person = message.person;
    Object.assign(its.hello, { name: message.name, guest: message.guest, spectating: message.spectating });
    its.askedAt = message.at;
    this.welcome(its, now, message.world === this.world);
  }

  makeLink(peer, now, epoch, number, asHost) {
    const link = this.replica.makeLink({
      to: (bytes) => this.transport.sendUnreliable(peer, bytes), sure: (bytes) => this.transport.sendTo(peer, bytes), epoch, now, host: asHost,
      limit: asHost ? Math.min(UP_LIMIT, UP_TOTAL / Math.max(1, this.replica.links.size + 1)) : UP_LIMIT,
    });
    link.number = number;
    link.peer = peer;
    return link;
  }

  welcome(its, now, resume) {
    const { replica } = this;
    const { number, id } = its.hello;
    if (its.link) replica.links.delete(its.link);
    its.faults = 0;
    const epoch = randomId();
    const link = this.makeLink(its.peer, now, epoch, number, true);
    its.link = link;
    this.leaving.delete(number);
    replica.here.add(number);
    this.players.learn({ number, id, ...its.hello, person: its.person });
    replica.links.add(link);
    replica.judgeAll();
    if (resume) replica.resume(link);
    else replica.tellAll(link);
    link.ready = !resume;
    its.telling = resume ? null : { seq: link.seq + 1, tick: replica.tick };
    this.control(its.peer, { t: 'welcome', at: its.askedAt, epoch, resume, world: this.world, time: now + replica.shift, now: replica.memory.now(), shared: [...this.shared], maxPlayers: this.maxPlayers });
    this.tellWho();
    const notes = this.events.notes?.() ?? [];
    if (notes.length > 0) this.control(its.peer, { t: 'notes', list: notes });
  }

  hearWelcome(its, message, now) {
    const { replica } = this;
    const old = replica.up;
    this.hosting = false;
    this.isPlaced = true;
    this.host = its.peer;
    this.wanted = null;
    this.line = [];
    this.lineAt = this.lostAt = Infinity;
    this.world = message.world;
    this.maxPlayers = message.maxPlayers;
    this.term = its.hello.term;
    this.since = its.hello.since;
    for (const other of this.peers.values()) other.link = null;
    replica.links.clear();
    replica.up = null;
    replica.isHost = false;
    replica.yielding = false;
    replica.here = new Set([this.number, its.hello.number]);
    const trip = message.at === undefined ? 0 : Math.max(0, Math.min(5000, now - message.at)) / 2;
    replica.shift = message.time + trip - now;
    replica.tick = ((now + replica.shift) * 60) / 1000;
    if (!message.resume) {
      replica.restart();
      replica.memory.shiftClock(message.now + (trip / 1000) * replica.memory.scale() - replica.memory.now());
    }
    const link = this.makeLink(its.peer, now, message.epoch, its.hello.number, false);
    replica.up = link;
    replica.links.add(link);
    this.shared = new Map(message.shared);
    for (const [name, value] of this.shared) this.events.shared(name, value);
    replica.judgeAll();
    this.joins = () => replica.join(link, message.resume ? old : null, message.resume);
    if (!this.arriving || message.resume) this.arrived();
    if (message.resume) replica.sendDigest(link);
    this.everyone(this.hello());
    this.events.joined();
  }

  hearWho({ list }) {
    const here = new Set([this.number]);
    this.line = [];
    for (const its of list) {
      here.add(its.number);
      if (its.number !== this.number) this.players.learn({ ...its, person: its.person ?? this.players.at(its.number).person });
      if (!its.host) this.line.push(its.number);
    }
    for (const player of this.players.byNumber.values()) if (!here.has(player.number)) player.here = false;
    this.replica.here = here;
    this.replica.judgeAll();
    this.events.who();
  }

  guestsInLine() {
    const ranks = this.ranks();
    const cost = (its) => (ranks.get(its.peer)?.worst ?? UNRANKED_MS) - (its.hello.number === this.heir ? PLACE_GAIN_MS : 0);
    const unreached = (its) => ranks.get(its.peer)?.unreachable ?? 0;
    const guests = [...this.peers.values()].filter((its) => its.link).sort((a, b) => Number(a.hello.hidden) - Number(b.hello.hidden) || unreached(a) - unreached(b) || cost(a) - cost(b) || a.link.pace.rtt - b.link.pace.rtt);
    this.heir = guests[0]?.hello.number ?? null;
    return guests;
  }

  tellWho() {
    this.whoDue = false;
    const guests = this.guestsInLine();
    const me = this.players.byNumber.get(this.number);
    const list = [{ number: this.number, id: me.id, host: true, person: this.profile.person, ...this.card() }];
    for (const { hello, person } of guests) list.push({ number: hello.number, id: hello.id, name: hello.name, guest: hello.guest, spectating: hello.spectating, person });
    for (const its of guests) {
      its.told ??= new Map();
      const news = list.map((entry) => {
        if (its.told.get(entry.number) === entry.person) return { ...entry, person: undefined };
        its.told.set(entry.number, entry.person);
        return entry;
      });
      this.control(its.peer, { t: 'who', list: news });
    }
    this.events.who();
  }

  setProfile(profile) {
    this.profile = { ...this.profile, ...profile };
    if (this.hosting) this.whoDue = true;
    else if (this.host !== null) this.control(this.host, { t: 'card', person: this.profile.person, ...this.card() });
  }

  hearCard(its, message) {
    Object.assign(its.hello, { name: message.name, guest: message.guest, spectating: message.spectating });
    its.person = message.person;
    if (!its.link) return;
    this.players.learn({ number: its.hello.number, id: its.hello.id, ...its.hello, person: its.person });
    this.whoDue = true;
  }

  hearBye(its, message, now) {
    its.bye = true;
    its.next = message.next ?? null;
    if (this.hosting && its.link) this.unlink(its, now, 0);
    if (this.host === its.peer) this.lose(now, its.next);
    its.hello = null;
  }

  lose(now, next) {
    const lost = this.host;
    this.host = null;
    this.lostAt = now;
    const its = this.peers.get(lost);
    if (its?.hello) its.hello.hosting = false;
    this.lostNumber = this.peers.get(lost)?.hello?.number ?? this.replica.up?.number ?? 0;
    if (next) this.line = [next, ...this.line.filter((number) => number !== next)];
    this.line = this.line.filter((number) => number !== this.lostNumber);
    if (this.wanted === lost) this.wanted = null;
    this.choose(now);
    if (this.wanted !== null) return;
    this.stepLine(now);
  }

  stepLine(now) {
    while (this.line.length > 0) {
      const [first] = this.line;
      if (first === this.number) {
        this.takeOver(now, false);
        return;
      }
      const its = [...this.peers.values()].find((other) => other.hello?.number === first);
      if (its) {
        this.lineAt = now + NEXT_IN_LINE_MS;
        if (its.hello.hosting) this.choose(now);
        return;
      }
      this.line.shift();
    }
    this.lineAt = Infinity;
    if (this.peers.size === 0) this.takeOver(now, false);
  }

  takeOver(now, alone) {
    const { replica } = this;
    this.isPlaced = true;
    this.hosting = true;
    this.host = this.wanted = null;
    this.lineAt = this.lostAt = Infinity;
    if (alone) this.since = Date.now();
    else this.term += this.term >= HOME_TERM ? 1 : PROVISIONAL_STEP;
    replica.links.clear();
    replica.up = null;
    replica.isHost = true;
    for (const number of replica.here) if (number !== this.number) this.leaving.set(number, now + ADOPT_AFTER_MS);
    replica.rule();
    this.joins = null;
    this.arriving = false;
    this.everyone(this.hello());
    this.choose(now);
    this.events.hosting();
  }

  tend(now) {
    for (const [number, at] of this.leaving) {
      if (now < at) continue;
      this.leaving.delete(number);
      if ([...this.peers.values()].some((its) => its.link && its.hello?.number === number)) continue;
      this.replica.here.delete(number);
      const player = this.players.byNumber.get(number);
      if (player) player.here = false;
      this.replica.away(number);
      this.replica.judgeAll();
      this.whoDue = true;
    }
    for (const its of this.peers.values()) {
      if (its.link && now - its.link.heardAt > SILENT_GUEST_MS) this.unlink(its, now, 0);
      if (its.link && its.telling && its.link.streams.length === 0 && its.link.isPast(its.telling.seq, its.telling.tick)) {
        its.telling = null;
        this.control(its.peer, { t: 'told', epoch: its.link.epoch });
      }
    }
    if (this.wanted !== null) this.askAgain(now);
    if (this.hidden) this.handOver(now);
    else if (this.isMoving(now)) this.handOver(now, this.moveTo);
    else this.replica.yielding = false;
  }

  ranks() {
    return new Map((this.transport.hostRanking?.() ?? []).map((rank) => [rank.peer, rank]));
  }

  betterHost() {
    const ranks = this.ranks();
    let cost = ranks.get(0);
    let best = null;
    if (!cost || this.peers.size < 2) return null;
    for (const its of this.peers.values()) {
      const rank = ranks.get(its.peer);
      if (!rank || !its.link?.ready || its.hello.hidden || its.hello.spectating) continue;
      if (rank.unreachable > cost.unreachable) continue;
      if (rank.unreachable === cost.unreachable && rank.worst > cost.worst - PLACE_GAIN_MS) continue;
      [best, cost] = [its, rank];
    }
    return best;
  }

  isMoving(now) {
    if (this.isPlaced || ![...this.peers.values()].some((its) => its.link?.ready)) return false;
    this.placeUntil ??= now + PLACE_WITHIN_MS;
    if (now >= this.placeUntil) {
      this.isPlaced = true;
      return false;
    }
    if (now >= this.placeAt) {
      this.placeAt = now + PLACE_EVERY_MS;
      const best = this.betterHost();
      this.moveTo = best && best === this.seenBetter ? best : null;
      this.seenBetter = best;
    }
    return this.moveTo !== null && this.peers.get(this.moveTo.peer) === this.moveTo;
  }

  askAgain(now) {
    if (now - this.askedAt < ASK_EVERY_MS) return;
    const its = this.peers.get(this.wanted);
    if (its?.hello?.hosting) this.ask(its, now, this.resumes);
    else this.wanted = null;
  }

  handOver(now, only = null) {
    if (now - this.handedAt < HANDOVER_EVERY_MS) return;
    const { replica } = this;
    if (!replica.yielding) {
      replica.yielding = true;
      this.yieldTick = replica.tick;
      for (const link of replica.links) link.yieldSeq = link.seq + 1;
      return;
    }
    const ready = [...this.peers.values()].filter((its) => its.link?.ready && !its.hello.hidden && !its.hello.spectating && its.link.queue.length < 32 && its.link.streams.length === 0 && its.link.heardSeq > 0 && its.link.isPast(its.link.yieldSeq ?? Infinity, this.yieldTick));
    const [heir] = only ? [only] : this.guestsInLine();
    if (only && !ready.includes(only)) return;
    if (only) ready.splice(0, ready.length, only);
    ready.sort((a, b) => Number(a !== heir) - Number(b !== heir) || a.link.pace.rtt - b.link.pace.rtt);
    if (ready.length === 0) return;
    this.handedAt = now;
    this.control(ready[0].peer, { t: 'take' });
  }

  follow(now) {
    const { up } = this.replica;
    if (this.host !== null && up && now - up.heardAt > SILENT_HOST_MS) this.lose(now, null);
    if (this.wanted !== null) this.askAgain(now);
    if (this.host !== null) return;
    if (now >= this.lineAt) {
      this.line.shift();
      this.stepLine(now);
    } else if (now - this.lostAt > LOST_ALONE_MS) {
      this.takeOver(now, true);
    }
  }

  setHidden(hidden) {
    if (this.hidden === hidden) return;
    this.hidden = hidden;
    this.handedAt = -Infinity;
    this.everyone(this.hello());
  }

  syncClock(now) {
    const { replica } = this;
    const { up, memory } = replica;
    if (up && up.shift !== null && up.shiftRtt !== Infinity) {
      const off = up.shift - replica.shift;
      replica.shift += Math.abs(off) > FAR_OFF_MS ? off : Math.max(-1, Math.min(1, off * 0.05));
      const behind = up.worldNow + ((now - up.worldNowAt) / 1000) * memory.scale() - memory.now();
      const by = Math.abs(behind) > FAR_OFF_MS / 1000 ? behind : Math.abs(behind) > 0.004 ? Math.max(-0.002, Math.min(0.002, behind)) : 0;
      if (by !== 0) {
        memory.shiftClock(by);
        replica.debt += by * 60;
      }
    }
    replica.tick = Math.max(replica.tick, ((now + replica.shift) * 60) / 1000);
  }

  sendAll(now, viewer) {
    for (const link of this.replica.links) link.send(now, viewer);
  }

  say(message) {
    if (this.hosting) this.hearTalk(null, message);
    else this.replica.up?.note(NOTE_TALK, encoder.encode(JSON.stringify(message)));
  }

  hearNote(link, kind, bytes) {
    if (kind !== NOTE_TALK) return;
    let message;
    try {
      message = JSON.parse(decoder.decode(bytes));
    } catch {
      return;
    }
    this.hearTalk(link, message);
  }

  hearTalk(link, message) {
    let told = message;
    if (this.hosting) {
      if (message.k === 'ask') told = { ...message, by: link ? link.number : this.number };
      if (message.k === 'chat') {
        if (link && !message.world && this.events.admits?.(link.number, message.channel) === false) return;
        const by = message.world ? 0 : link ? link.number : this.number;
        told = { ...message, by, name: this.players.byNumber.get(by)?.name ?? '', id: randomId(), time: Date.now() };
      }
      const bytes = encoder.encode(JSON.stringify(told));
      for (const other of this.replica.links) if (told.k === 'chat' || other !== link) other.note(NOTE_TALK, bytes);
    }
    if (told.k === 'set') {
      this.shared.set(told.name, told.value);
      if (link) this.events.shared(told.name, told.value);
    } else if (told.k === 'chat') {
      this.events.chat(told);
    } else if (told.k === 'ask') {
      this.events.asked?.(told);
    }
  }

  share(name, value) {
    this.say({ k: 'set', name, value });
    this.shared.set(name, value);
  }

  remove(number) {
    if (!this.hosting) return;
    this.removed.add(number);
    for (const its of this.peers.values()) if (its.hello?.number === number) this.control(its.peer, { t: 'removed' });
  }

  reset(now) {
    if (!this.hosting) {
      if (this.host !== null) this.control(this.host, { t: 'reset' });
      return;
    }
    this.world = randomId();
    this.replica.restart();
    this.replica.memory.shiftClock(-this.replica.memory.now());
    for (const its of this.peers.values()) if (its.link) this.wipe(its, now);
  }

  wipe(its, now) {
    its.askedAt = undefined;
    this.welcome(its, now, false);
  }

  bye() {
    this.replica.links.clear();
    const next = this.hosting ? this.guestsInLine()[0]?.hello.number ?? null : null;
    this.everyone({ t: 'bye', next });
    this.transport.leave();
  }
}
