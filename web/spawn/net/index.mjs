import { again } from '../device/again.mjs';
import { bind, hasAuthority, runs } from './authority.mjs';
import { randomId } from './bytes.mjs';
import { Keeper, Shelf } from './keep.mjs';
import { partyOf } from './party.mjs';
import { beMe, beRoom, idText, Player, Players, spectate } from './players.mjs';
import { Replica } from './replica.mjs';
import { makeChat, makeRoom } from './room.mjs';
import { Session } from './session.mjs';
import { LateWire, openWire } from './wire.mjs';

const SWEEP_TICKS = 600;
export const ROOM = /^[\w.-]{1,64}$/;
const FIRST_ROOM = 'main';
const OPEN_ROOM = /^main(-\d+)?$/;

const nothing = () => {};

export async function claimSeat(game, browser) {
  if (!browser.claim) return 0;
  try {
    return await browser.claim(`spawn-seat:${game}`);
  } catch {
    return 0;
  }
}

export const identity = (shelf, slot) => {
  const kept = shelf.read(`${slot}:id`);
  if (kept?.number > 0 && Number.isInteger(kept.rest)) return kept;
  const made = { number: randomId(), rest: randomId() };
  shelf.write(`${slot}:id`, made);
  return made;
};

export const homeRoom = (shelf, slot) => {
  const kept = shelf.read(`${slot}:home`);
  if (typeof kept === 'string' && ROOM.test(kept)) return kept;
  const made = `${randomId().toString(36)}${randomId().toString(36)}`;
  shelf.write(`${slot}:home`, JSON.stringify(made));
  return made;
};

export const pageBrowser = () => ({
  local: globalThis.localStorage,
  database: globalThis.indexedDB,
  href: globalThis.location.href,
  go: (href) => globalThis.location.assign(href),
  again: () => globalThis.location.reload(),
  clock: () => performance.now(),
  claim: async (seat) => {
    const { claimSlot } = await again(() => import('../../shell/seat-key.mjs'), 'shell/seat-key.mjs');
    if (!globalThis.navigator?.locks) return 0;
    const slot = await claimSlot(seat, globalThis.sessionStorage);
    if (slot !== null) globalThis.sessionStorage.setItem(seat, String(slot));
    return slot;
  },
  wire: openWire,
});

export async function createNet(source, config) {
  const memory = source.raw ?? source;
  const { game, build = '', own = null, looks = {}, viewer = () => null, browser = pageBrowser(), playerChanged = nothing, emit = nothing, isBuild = false } = config;
  const slot = await claimSeat(game, browser);
  const shelf = new Shelf(game, slot === null ? { local: null, database: null } : browser);
  const { number, rest } = identity(shelf, slot);
  const address = new URL(browser.href);
  const asked = address.searchParams.get('room');
  const invited = asked !== null && ROOM.test(asked);
  const roomId = invited ? asked : FIRST_ROOM;
  const isOpen = OPEN_ROOM.test(roomId);
  const isUnkept = roomId.startsWith('.');
  const relay = address.searchParams.get('relay') || config.relay || null;
  const saved = isUnkept ? null : await shelf.readRoom(roomId);
  const replica = new Replica(memory, { number, author: randomId() });
  let session = null;
  const askers = [];
  const players = new Players(playerChanged, { ...looks, partyOf: (player) => (session ? partyOf(player, session.shared, players) : null) });
  const self = players.add(new Player(idText(number, rest), number));
  own?.begin?.(self.id);
  beMe(self, own);
  const keeper = new Keeper(replica, shelf, { slot, build, room: roomId });
  const now = () => browser.clock();
  let solo = false;
  let ticks = 0;
  let ended = false;
  const wire = new LateWire(() => browser.wire({ relay, room: roomId, namespace: `spawn-${game}`, displayName: `seat${slot ?? 'more'}` }));
  const link = (room) => {
    const to = new URL(address.href);
    to.hash = '';
    to.searchParams.set('room', room);
    return to.href;
  };
  const roomNow = () => (session.hosting && !isUnkept ? { name: roomId, term: session.term, since: session.since, world: session.world } : null);
  const leave = () => {
    if (ended) return;
    ended = true;
    keeper.saveAll(now(), roomNow());
    session.bye();
  };
  const go = {
    now,
    to: (room) => {
      if (!ROOM.test(room.replace(/^\./, ''))) throw new Error(`room.join("${room}"): a room's name has letters, digits, "-", "_" and "."`);
      leave();
      browser.go(link(room));
    },
    again: () => {
      leave();
      browser.again();
    },
    alone: () => {
      if (solo) return;
      solo = true;
      session.bye();
      if (!session.hosting) session.takeOver(now(), true);
    },
    spectate: (watches) => {
      session.spectating = watches;
      session.setProfile({});
      if (watches) spectate(true);
      else beMe(self, own);
    },
    slot: (turn) => keeper.toSlot(turn),
    spectators: () => players.here().filter((player) => player.spectating),
  };
  const chat = makeChat({ session: () => session, players, shelf, clock: now });
  const room = makeRoom({ session: () => session, go, memory, isBuild });
  session = new Session({
    replica, players, transport: wire, build,
    term: isOpen ? 0 : saved?.term ?? 0,
    since: isOpen ? Date.now() : saved?.since ?? Date.now(),
    settles: isOpen,
    world: saved?.world ?? randomId(),
    arriving: invited,
    events: {
      full: (next) => go.to(next),
      removed: () => go.to(`${randomId().toString(36)}`),
      nextRoom: () => {
        const [, base, turn] = /^(.*?)(?:-(\d+))?$/.exec(roomId);
        return `${base}-${Number(turn ?? 1) + 1}`;
      },
      otherBuild: (other) => emit('otherbuild', other),
      joined: () => emit('joined'),
      hosting: () => emit('hosting'),
      who: () => emit('who'),
      shared: (name, value) => {
        if (name === 'time.scale') memory.setScale(value);
        else if (name === 'room.maxPlayers') session.maxPlayers = value;
      },
      asked: (told) => askers.forEach((hear) => hear(told)),
      chat: (told) => {
        chat.keep(told);
        emit('chat', chat.line(told));
      },
      admits: (by, channel) => chat.admits(by, channel),
      notes: () => chat.kept(),
      note: (told) => {
        const line = chat.learn(told);
        if (line) emit('chat', line);
      },
    },
  });
  beRoom(room, chat);
  bind(replica, memory);
  const net = {
    replica, session, players, room, chat, shelf,
    me: number,
    slot,
    get mine() { return replica.mine; },
    get isHost() { return replica.isHost; },
    hasAuthority, runs,
    waits: () => session.arriving && !solo,
    busy: (row) => replica.busy(row),
    makerOf: (row) => players.at(replica.makerOf(row)),
    tell: (text, channel) => chat.tell(text, channel),
    grow: (rows) => replica.grow(rows),
    made: (row, origin) => replica.made(row, origin),
    claim: (row) => replica.claim(row),
    added: (id, row, scalar, delta) => replica.added(id, row, scalar, delta),
    lawed: (id, row, scalar) => replica.lawed(id, row, scalar),
    kept: () => shelf.read(`${slot}:me`)?.things ?? [],
    restore: () => {
      replica.scan();
      if (saved) keeper.restoreRoom(saved);
      return keeper.restore();
    },
    before: () => {
      const time = now();
      if (ticks === 0) {
        room.begin(roomId);
        if (!solo) wire.start();
        emit('server', false);
      }
      replica.scan();
      session.syncClock(time);
      if (!solo) session.update(time);
      replica.play();
    },
    after: () => {
      const time = now();
      ticks += 1;
      if (ticks === 1) for (const line of chat.recall()) emit('chat', line);
      replica.scan();
      replica.rest();
      if (ticks % SWEEP_TICKS === 0) replica.sweep();
      if (!solo) session.sendAll(time, viewer());
      keeper.tick(time, roomNow());
    },
    profile: (profile) => session.setProfile(profile),
    share: (name, value) => session.share(name, value),
    onAsked: (hear) => askers.push(hear),
    invite: () => link(roomId),
    invited,
    hidden: (hidden) => {
      session.setHidden(hidden);
      if (hidden) keeper.saveAll(now(), roomNow());
    },
    leave,
    state: () => ({
      room: roomId, role: session.hosting ? 'host' : session.host === null ? 'seeking' : 'guest',
      players: players.here().length, wire: wire.failure ?? (wire.wire ? 'open' : 'opening'),
      trouble: session.trouble ?? shelf.trouble,
      links: [...replica.links].map((its) => ({ rtt: Math.round(its.pace.rtt), rate: Math.round(its.pace.rate), waiting: its.queue.length, streams: its.streams.length, delay: Math.round(its.delay), ...its.stats })),
    }),
  };
  if (own) session.setProfile({ name: own.name ?? '', guest: own.guest !== false, person: own.person });
  return net;
}
