import { randomId } from '../../spawn/net/bytes.mjs';
import { claimSeat, homeRoom, identity, pageBrowser, ROOM } from '../../spawn/net/index.mjs';
import { Shelf } from '../../spawn/net/keep.mjs';
import { idText, Player, Players } from '../../spawn/net/players.mjs';
import { Session } from '../../spawn/net/session.mjs';
import { HOME_RELAY, LateWire } from '../../spawn/net/wire.mjs';
import { clientOf, Rows } from './rows.mjs';
import { TablesForHeir } from './tables.mjs';

const WAIT_STEP_MS = 16;
const BEAT_MS = 200;
const SPOT_EVERY_MS = 5000;
const ROOM_EVERY_MS = 30000;
const FORMAT = 6;

const words = (address) => Object.fromEntries(new URLSearchParams(address.searchParams.get('linkQuery') ?? ''));

export function createRooms(kit, { browser = pageBrowser(), sleep = (ms) => new Promise((resolve) => { setTimeout(resolve, ms); }) } = {}) {
  const { game, world, page } = kit;
  const site = kit.site ?? {};
  const address = new URL(browser.href);
  const asked = address.searchParams.get('room');
  const invited = asked !== null && ROOM.test(asked);
  const alone = game.config?.engine?.networking?.mode === 'singleplayer';
  const build = game.build ?? '';
  const started = Date.now() - browser.clock();
  let offset = 0;
  const memory = { now: () => (browser.clock() + started + offset) / 1000, scale: () => 1, shiftClock: (seconds) => { offset += seconds * 1000; } };
  let [shelf, slot, roomId, saved, rows, session, wire, players, userId, tables] = [];
  let made = 0;
  let boot = '';
  let ended = false;
  let savedChanges = 0;
  let spotAt = -Infinity;
  let roomAt = 0;
  let framedAt = -Infinity;
  let countedAt = -Infinity;
  const lastSecond = { netInBytes: 0, netOutBytes: 0, netInMessages: 0, netOutMessages: 0 };
  const spot = new Float64Array(7);

  const roomNow = () => (session.hosting ? { name: roomId, term: session.term, since: session.since, world: session.world } : null);

  const localBody = () => world.row(`player/${rooms.clientId}`);

  const saveSpot = () => {
    const row = localBody();
    if (!row) return;
    world.poseOf(row, spot);
    shelf.write(`${slot}:at:${roomId}`, { place: row.place, feet: [...spot.subarray(0, 3)], turn: [...spot.subarray(3, 7)] });
  };

  const saveRoom = (now) => {
    const room = roomNow();
    if (room === null || rows.changes === savedChanges) return;
    savedChanges = rows.changes;
    roomAt = now;
    shelf.writeRoom(room.name, { ...room, format: FORMAT, build, kept: world.save() });
  };

  const saveAll = () => {
    if (!rows?.began) return;
    saveSpot();
    saveRoom(browser.clock());
  };

  const leave = () => {
    if (ended || !session) return;
    ended = true;
    saveAll();
    session.bye();
  };

  const link = (room) => {
    const to = new URL(address.href);
    to.hash = '';
    to.searchParams.set('room', room);
    return to.href;
  };

  const go = (room) => {
    leave();
    browser.go(link(room));
  };

  const heirLink = () => {
    for (const its of rows.links) if (its.number === session.heir) return its;
    return null;
  };

  const update = () => {
    const now = browser.clock();
    session.syncClock(now);
    if (!alone) session.update(now);
  };

  const beatAlone = async () => {
    while (!ended) {
      await sleep(BEAT_MS);
      const now = browser.clock();
      if (ended || now - framedAt < 2 * BEAT_MS) continue;
      update();
      session.sendAll(now, null);
    }
  };

  const begin = async () => {
    const kept = await page?.kept?.read?.();
    const at = shelf.read(`${slot}:at:${roomId}`);
    const own = page?.me ?? {};
    rows.me = {
      clientId: rooms.clientId, userId, displayName: own.name || null, isGuest: own.guest !== false,
      arrival: { kind: at ? 'rejoin' : invited ? 'join' : 'link', request: { room: asked, query: words(address) } },
    };
    entry = { ...rows.me, isLocal: true, state: kept?.state ?? null, at };
  };
  let entry = null;

  const rooms = {
    clientId: null,
    get userId() { return userId; },
    get slot() { return slot ?? null; },
    get isHost() { return rows?.isHost ?? true; },
    get id() { return roomId; },
    get latencyMs() { return rows?.up?.pace.rtt ? Math.round(rows.up.pace.rtt) : rows?.isHost === false ? null : 0; },

    async ready() {
      slot = await claimSeat(game.id, browser);
      shelf = new Shelf(game.id, slot === null ? { local: null, database: null } : browser);
      const { number, rest } = identity(shelf, slot);
      roomId = invited ? asked : homeRoom(shelf, slot);
      saved = await shelf.readRoom(roomId);
      boot = randomId().toString(36);
      userId = idText(number, rest);
      rooms.clientId = clientOf(number);
      players = new Players();
      players.add(Object.assign(new Player(userId, number), { here: true }));
      rows = rooms.rows = new Rows(world, { number, memory, clock: browser.clock });
      tables = new TablesForHeir(world, (error) => page?.toast?.('The tables of the room were not handed on: ' + error.message));
      rows.onTables = (at, length, piece) => tables.hear(at, length, piece);
      wire = new LateWire(() => browser.wire({ relay: address.searchParams.get('relay') || site.relay || HOME_RELAY, room: roomId, namespace: `spawn-${game.id}`, displayName: `seat${slot ?? 'more'}` }));
      session = new Session({
        replica: rows, players, transport: wire, build,
        term: saved?.term ?? (invited ? 0 : 1), since: saved?.since ?? Date.now(), world: saved?.world ?? randomId(),
        maxPlayers: game.config?.routing?.maxPlayers ?? 0, arriving: invited && !alone,
        events: {
          full: (next) => go(next),
          removed: () => go(randomId().toString(36)),
          nextRoom: () => {
            const [, base, turn] = /^(.*?)(?:-(\d+))?$/.exec(roomId);
            return `${base}-${Number(turn ?? 1) + 1}`;
          },
          otherBuild: () => page?.toast?.('Someone here runs another version of this game. Reload the page to play together.'),
          joined: () => rows.rejudged(),
          hosting: () => rows.rejudged(),
          who: () => rows.seen(new Set(players.here().map((player) => player.number))),
          shared() {}, chat() {},
        },
      });
      if (!alone) wire.start();
      while (session.arriving && !alone) {
        update();
        rows.links.forEach((its) => its.send(browser.clock()));
        await sleep(WAIT_STEP_MS);
      }
      await begin();
      if (!alone) beatAlone();
    },

    frame() {
      if (ended) return;
      framedAt = browser.clock();
      if (entry !== null) {
        if (rows.isHost && saved?.format === FORMAT && saved.build === build) world.restore(saved.kept);
        saved = null;
        const mine = entry;
        entry = null;
        rows.begin();
        world.join(mine);
      }
      update();
      rows.show();
    },

    sent() {
      if (ended || !rows.began) return;
      const now = browser.clock();
      rows.rest();
      if (rows.isHost && !alone) tables.send(heirLink(), now);
      if (!alone) session.sendAll(now, null);
      if (now - countedAt >= 1000) {
        const seconds = Math.max(1, (now - countedAt) / 1000);
        for (const name of Object.keys(lastSecond)) {
          lastSecond[name] = Number.isFinite(seconds) ? Math.round(rows.traffic[name] / seconds) : 0;
          rows.traffic[name] = 0;
        }
        countedAt = now;
      }
      if (now - spotAt >= SPOT_EVERY_MS) {
        spotAt = now;
        saveSpot();
      }
      if (now - roomAt >= ROOM_EVERY_MS) saveRoom(now);
    },

    hidden(hidden) {
      session?.setHidden(hidden);
      if (hidden) saveAll();
    },
    leave,
    newId() {
      made += 1;
      return `${rooms.clientId}-${boot}-${made.toString(36)}`;
    },
    runs: (row) => rows.runs(row),
    runsProgram: () => rows.isHost,
    simulatedBy: (row) => {
      const runner = rows.runner(row);
      return runner === 0 ? 'server' : clientOf(runner);
    },
    claim: (row) => rows.claim(row),
    now: () => Math.round(memory.now() * 1000),
    event: (event) => rows.event(event),
    stats: () => lastSecond,
    people: () => players.here().map((player) => clientOf(player.number)),
    invite: () => (alone ? null : { url: link(roomId) }),
    menu: () => [],
    waits: () => session.arriving,
    state: () => ({
      room: roomId, role: session.hosting ? 'host' : session.host === null ? 'seeking' : 'guest', players: players.here().length,
      wire: wire.failure ?? (wire.wire ? 'open' : 'opening'), trouble: session.trouble ?? shelf.trouble,
      moving: rows.movers.size, gliding: rows.glides.size,
      links: [...rows.links].map((its) => ({ rtt: Math.round(its.pace.rtt), waiting: its.queue.length, open: its.flown.length, ...its.stats })),
    }),
  };
  return rooms;
}
