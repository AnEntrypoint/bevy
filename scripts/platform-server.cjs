'use strict';
const http = require('http');

const ONLINE_MS = 60000;
const NAME = /^[A-Za-z0-9_]{2,16}$/;
function voxelsOk(v) {
  if (v === undefined) return true;
  if (!Array.isArray(v) || v.length < 1 || v.length > 16) return false;
  const w = typeof v[0] === 'string' ? v[0].length : 0;
  return w >= 1 && w <= 16 && v.every((r) => typeof r === 'string' && r.length === w && /^[.#]+$/.test(r)) && v.some((r) => r.includes('#'));
}

const STORE = { hat: { price: 30, once: true }, potion: { price: 5, once: false } };

function createPlatform(clock) {
  const now = clock || (() => Date.now());
  const accounts = new Map();
  const invites = new Set();
  const presence = new Map();
  const channels = new Map();
  const notes = new Map();
  const boards = new Map();
  const worlds = new Map();
  const moments = [];
  const parties = new Map();
  const guilds = new Map();
  const waiting = new Map();
  const assets = new Map();
  const trophyFiles = new Map();
  let seq = 0;
  const ok = (body, status) => ({ status: status || 200, body });
  const fail = (status, error) => ({ status, body: { error } });
  const online = (name) => presence.has(name) && now() - presence.get(name) < ONLINE_MS;
  const view = (a) => ({
    name: a.name,
    guest: a.guest,
    credits: a.credits,
    owns: [...a.owns].sort(),
    friends: [...a.friends].sort(),
    achievements: [...a.achievements].sort(),
    trophies: Object.fromEntries(a.trophies),
    online: online(a.name),
  });

  function createAccount(b) {
    if (typeof b.name !== 'string' || !NAME.test(b.name)) return fail(400, 'name must be 2-16 letters, digits or _');
    if (accounts.has(b.name)) return fail(409, 'name taken');
    const a = { name: b.name, guest: !!b.guest, credits: 0, owns: new Set(), friends: new Set(), achievements: new Set(), trophies: new Map() };
    accounts.set(b.name, a);
    return ok(view(a), 201);
  }

  function rename(from, to) {
    const a = accounts.get(from);
    if (!a) return fail(404, 'no account');
    if (typeof to !== 'string' || !NAME.test(to)) return fail(400, 'bad name');
    if (accounts.has(to)) return fail(409, 'name taken');
    accounts.delete(from);
    a.name = to;
    accounts.set(to, a);
    for (const other of accounts.values()) {
      if (other.friends.delete(from)) other.friends.add(to);
    }
    if (presence.has(from)) {
      presence.set(to, presence.get(from));
      presence.delete(from);
    }
    for (const store of [waiting, notes]) {
      if (store.has(from)) {
        store.set(to, store.get(from));
        store.delete(from);
      }
    }
    return ok(view(a));
  }

  function say(b) {
    if (!accounts.has(b.from)) return fail(404, 'no account');
    if (typeof b.text !== 'string' || b.text.length === 0 || b.text.length > 200) return fail(400, 'message must be 1-200 characters');
    const list = channels.get(b.channel) || [];
    const msg = { id: ++seq, from: b.from, text: b.text };
    list.push(msg);
    channels.set(b.channel, list);
    return ok(msg, 201);
  }

  function unsay(channel, b) {
    const list = channels.get(channel) || [];
    const msg = list.find((m) => m.id === b.id);
    if (!msg) return fail(404, 'no message');
    if (msg.from !== b.from) return fail(403, 'only the author can unsay');
    channels.set(channel, list.filter((m) => m !== msg));
    return ok({ removed: msg.id });
  }

  function purchase(b) {
    const a = accounts.get(b.player);
    if (!a) return fail(404, 'no account');
    const item = STORE[b.item];
    if (!item) return fail(404, 'no such item');
    if (item.once && a.owns.has(b.item)) return fail(409, 'already owned');
    if (a.credits < item.price) return fail(402, 'not enough credits');
    a.credits -= item.price;
    a.owns.add(b.item);
    return ok(view(a));
  }

  function publishable(w) {
    if (!w.cover) return 'a cover is needed';
    if (w.ageRating === null) return 'an age rating is needed';
    return null;
  }

  function worldAction(name, action, b) {
    const w = worlds.get(name);
    if (!w) return fail(404, 'no world');
    if (action === 'publish') {
      if (w.status === 'published') return fail(409, 'already published');
      if (w.status === 'archived') return fail(409, 'archived');
      const why = publishable(w);
      if (why) return fail(422, why);
      w.status = 'published';
    } else if (action === 'unpublish') {
      if (w.status !== 'published') return fail(409, 'not published');
      w.status = 'unpublished';
    } else if (action === 'archive') {
      w.archivedFrom = w.status;
      w.status = 'archived';
    } else if (action === 'unarchive') {
      if (w.status !== 'archived') return fail(409, 'not archived');
      w.status = w.archivedFrom;
    } else if (action === 'version') {
      w.versions.push({ n: w.versions.length + 1, note: String(b.note || '') });
    } else if (action === 'review') {
      if (!accounts.has(b.player)) return fail(404, 'no account');
      if (!Number.isInteger(b.stars) || b.stars < 1 || b.stars > 5) return fail(400, 'stars must be 1-5');
      w.reviews.set(b.player, b.stars);
    } else if (action === 'design') {
      w.design = String(b.text || '');
      w.history.push({ n: w.history.length + 1, text: w.design });
    } else if (action === 'like') {
      if (!accounts.has(b.player)) return fail(404, 'no account');
      w.likes.add(b.player);
    }
    return ok(worldView(name, w));
  }

  function worldView(name, w) {
    return {
      name,
      status: w.status,
      cover: w.cover,
      ageRating: w.ageRating,
      versions: w.versions,
      design: w.design,
      likes: w.likes.size,
      rating: w.reviews.size ? [...w.reviews.values()].reduce((s, v) => s + v, 0) / w.reviews.size : null,
    };
  }

  const routes = [
    ['POST', /^\/accounts$/, (_, b) => createAccount(b)],
    ['GET', /^\/accounts\/([^/]+)$/, (m) => (accounts.has(m[1]) ? ok(view(accounts.get(m[1]))) : fail(404, 'no account'))],
    ['POST', /^\/accounts\/([^/]+)\/rename$/, (m, b) => rename(m[1], b.to)],
    ['POST', /^\/accounts\/([^/]+)\/grant$/, (m, b) => {
      const a = accounts.get(m[1]);
      if (!a) return fail(404, 'no account');
      a.credits += Number(b.amount) || 0;
      return ok(view(a));
    }],
    ['POST', /^\/presence$/, (_, b) => {
      if (!accounts.has(b.name)) return fail(404, 'no account');
      presence.set(b.name, now());
      const delivered = waiting.get(b.name) || [];
      waiting.delete(b.name);
      return ok({ online: true, waiting: delivered });
    }],
    ['GET', /^\/online$/, () => ok({ online: [...accounts.keys()].filter(online).sort() })],
    ['POST', /^\/friends\/invite$/, (_, b) => {
      if (!accounts.has(b.from) || !accounts.has(b.to)) return fail(404, 'no account');
      invites.add(b.from + '>' + b.to);
      return ok({ invited: b.to });
    }],
    ['POST', /^\/friends\/accept$/, (_, b) => {
      if (!invites.has(b.from + '>' + b.to)) return fail(404, 'no invite');
      invites.delete(b.from + '>' + b.to);
      accounts.get(b.from).friends.add(b.to);
      accounts.get(b.to).friends.add(b.from);
      return ok({ friends: [b.from, b.to] });
    }],
    ['POST', /^\/chat$/, (_, b) => say(b)],
    ['GET', /^\/channels$/, () => ok({ channels: [...channels.keys()].sort() })],
    ['GET', /^\/chat\/([^/]+)$/, (m) => ok({ messages: channels.get(m[1]) || [] })],
    ['POST', /^\/chat\/([^/]+)\/unsay$/, (m, b) => unsay(m[1], b)],
    ['POST', /^\/notifications$/, (_, b) => {
      if (!accounts.has(b.to)) return fail(404, 'no account');
      const list = notes.get(b.to) || [];
      list.push(String(b.text || ''));
      notes.set(b.to, list);
      return ok({ count: list.length }, 201);
    }],
    ['GET', /^\/notifications\/([^/]+)$/, (m) => ok({ notifications: notes.get(m[1]) || [] })],
    ['POST', /^\/moments$/, (_, b) => {
      if (!accounts.has(b.player)) return fail(404, 'no account');
      const moment = { id: ++seq, player: b.player, clip: String(b.clip || '') };
      moments.push(moment);
      return ok(moment, 201);
    }],
    ['GET', /^\/moments$/, () => ok({ moments })],
    ['POST', /^\/scores$/, (_, b) => {
      if (!accounts.has(b.player)) return fail(404, 'no account');
      if (!boards.has(b.board)) boards.set(b.board, { direction: b.direction === 'lower' ? 'lower' : 'higher', best: new Map() });
      const board = boards.get(b.board);
      const old = board.best.get(b.player);
      const better = old === undefined || (board.direction === 'higher' ? b.score > old : b.score < old);
      if (better) board.best.set(b.player, b.score);
      return ok({ kept: better });
    }],
    ['GET', /^\/boards\/([^/]+)$/, (m) => {
      const board = boards.get(m[1]);
      if (!board) return fail(404, 'no board');
      const rows = [...board.best.entries()].map(([player, score]) => ({ player, score }));
      rows.sort((a, c) => (board.direction === 'higher' ? c.score - a.score : a.score - c.score));
      return ok({ direction: board.direction, rows });
    }],
    ['POST', /^\/achievements$/, (_, b) => {
      const a = accounts.get(b.player);
      if (!a) return fail(404, 'no account');
      a.achievements.add(String(b.id));
      return ok(view(a));
    }],
    ['POST', /^\/purchases$/, (_, b) => purchase(b)],
    ['POST', /^\/worlds$/, (_, b) => {
      if (typeof b.world !== 'string' || !NAME.test(b.world)) return fail(400, 'bad world name');
      if (worlds.has(b.world)) return fail(409, 'world exists');
      worlds.set(b.world, { status: 'draft', cover: b.cover || null, ageRating: b.ageRating === undefined ? null : b.ageRating, versions: [{ n: 1, note: 'created' }], likes: new Set(), reviews: new Map(), design: '', history: [] });
      return ok(worldView(b.world, worlds.get(b.world)), 201);
    }],
    ['GET', /^\/worlds\/([^/]+)$/, (m) => (worlds.has(m[1]) ? ok(worldView(m[1], worlds.get(m[1]))) : fail(404, 'no world'))],
    ['POST', /^\/worlds\/([^/]+)\/(publish|unpublish|archive|unarchive|version|review|like|design)$/, (m, b) => worldAction(m[1], m[2], b)],
    ['POST', /^\/party$/, (_, b) => {
      if (!accounts.has(b.leader)) return fail(404, 'no account');
      const id = ++seq;
      parties.set(id, new Set([b.leader]));
      return ok({ id, members: [b.leader] }, 201);
    }],
    ['POST', /^\/party\/(\d+)\/(join|leave)$/, (m, b) => {
      const p = parties.get(Number(m[1]));
      if (!p) return fail(404, 'no party');
      if (!accounts.has(b.player)) return fail(404, 'no account');
      if (m[2] === 'join') p.add(b.player);
      else p.delete(b.player);
      return ok({ id: Number(m[1]), members: [...p].sort() });
    }],
    ['GET', /^\/party\/(\d+)$/, (m) => {
      const p = parties.get(Number(m[1]));
      return p ? ok({ id: Number(m[1]), members: [...p].sort() }) : fail(404, 'no party');
    }],
    ['POST', /^\/guilds$/, (_, b) => {
      if (!accounts.has(b.leader)) return fail(404, 'no account');
      if (guilds.has(b.name)) return fail(409, 'guild exists');
      guilds.set(b.name, new Set([b.leader]));
      return ok({ name: b.name, members: [b.leader] }, 201);
    }],
    ['POST', /^\/guilds\/([^/]+)\/join$/, (m, b) => {
      const g = guilds.get(m[1]);
      if (!g) return fail(404, 'no guild');
      if (!accounts.has(b.player)) return fail(404, 'no account');
      g.add(b.player);
      return ok({ name: m[1], members: [...g].sort() });
    }],
    ['GET', /^\/guilds\/([^/]+)$/, (m) => {
      const g = guilds.get(m[1]);
      return g ? ok({ name: m[1], members: [...g].sort() }) : fail(404, 'no guild');
    }],
    ['POST', /^\/trophies$/, (_, b) => {
      const a = accounts.get(b.player);
      if (!a) return fail(404, 'no account');
      if (!voxelsOk(b.voxels)) return fail(400, 'voxels must be 1-16 equal rows of . and #, with a #');
      a.trophies.set(String(b.id), String(b.tier || 'bronze'));
      if (b.voxels !== undefined) trophyFiles.set(b.player + '/' + b.id, b.voxels);
      return ok(view(a), 201);
    }],
    ['GET', /^\/trophies\/([^/]+)\/([^/]+)$/, (m) => (trophyFiles.has(m[1] + '/' + m[2]) ? ok({ voxels: trophyFiles.get(m[1] + '/' + m[2]) }) : fail(404, 'no trophy file'))],
    ['POST', /^\/waiting$/, (_, b) => {
      if (!accounts.has(b.from) || !accounts.has(b.to)) return fail(404, 'no account');
      const list = waiting.get(b.to) || [];
      list.push({ from: b.from, text: String(b.text || '') });
      waiting.set(b.to, list);
      return ok({ queued: list.length }, 201);
    }],
    ['GET', /^\/worlds\/([^/]+)\/history$/, (m) => (worlds.has(m[1]) ? ok({ history: worlds.get(m[1]).history }) : fail(404, 'no world'))],
    ['POST', /^\/cdn$/, (_, b) => {
      const m = /^([0-9a-f]{16})\.(png|glb|wgsl|obj|ktx2)$/.exec(String(b.name || ''));
      if (!m) return fail(400, 'asset name must be its content hash and an allowed extension');
      const data = Buffer.from(String(b.data || ''), 'base64');
      if (data.length > 64 * 1024 * 1024) return fail(413, 'asset is larger than 64 MiB');
      if (fnv1a64(data) !== m[1]) return fail(422, 'content does not match its name');
      assets.set(b.name, data);
      return ok({ name: b.name, bytes: data.length }, 201);
    }],
    ['GET', /^\/cdn\/([^/]+)$/, (m) => (assets.has(m[1]) ? ok({ name: m[1], data: assets.get(m[1]).toString('base64') }) : fail(404, 'no asset'))],
    ['GET', /^\/mods$/, () => ok({ mods: [...worlds.entries()].filter(([, w]) => w.status === 'published').map(([n, w]) => worldView(n, w)) })],
  ];

  return {
    handle(method, path, body) {
      for (const [verb, re, fn] of routes) {
        if (verb !== method) continue;
        const m = re.exec(path);
        if (m) return fn(m, body || {});
      }
      return fail(404, 'no route');
    },
  };
}

function serve(port, clock) {
  const platform = createPlatform(clock);
  const server = http.createServer((req, res) => {
    let raw = '';
    req.on('data', (c) => { raw += c; });
    req.on('end', () => {
      let body = {};
      try {
        body = raw ? JSON.parse(raw) : {};
      } catch (e) {
        res.writeHead(400, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ error: 'bad json' }));
        return;
      }
      const out = platform.handle(req.method, req.url.split('?')[0], body);
      res.writeHead(out.status, { 'content-type': 'application/json' });
      res.end(JSON.stringify(out.body));
    });
  });
  return new Promise((resolve) => server.listen(port, '127.0.0.1', () => resolve({ server, port: server.address().port })));
}

function fnv1a64(buf) {
  let h = 0xcbf29ce484222325n;
  for (const b of buf) {
    h ^= BigInt(b);
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return h.toString(16).padStart(16, '0');
}

module.exports = { createPlatform, serve, fnv1a64 };

if (require.main === module) {
  serve(Number(process.env.PORT || 8193)).then(({ port }) => {
    process.stdout.write('platform server on ' + port + '\n');
  });
}
