const WebSocket = require('ws');

const port = Number(process.argv[2] || 8120);
const host = process.env.RELAY_HOST || '127.0.0.1';
const events = [];
const seen = new Set();

const tagValues = (event, name) => event.tags.filter((tag) => tag[0] === name).map((tag) => tag[1]);

const matches = (event, filter) => {
  if (filter.ids && !filter.ids.includes(event.id)) return false;
  if (filter.authors && !filter.authors.includes(event.pubkey)) return false;
  if (filter.kinds && !filter.kinds.includes(event.kind)) return false;
  if (filter.since !== undefined && event.created_at < filter.since) return false;
  if (filter.until !== undefined && event.created_at > filter.until) return false;
  for (const key of Object.keys(filter)) {
    if (!key.startsWith('#')) continue;
    const wanted = filter[key];
    if (!tagValues(event, key.slice(1)).some((value) => wanted.includes(value))) return false;
  }
  return true;
};

const wss = new WebSocket.Server({ host, port });
wss.on('connection', (socket, request) => {
  process.stdout.write('relay connect ' + (request.socket.remoteAddress || '') + ' ' + (request.url || '') + '\n');
  console.log('CONNECT ' + request.socket.remoteAddress);
  const subs = new Map();
  const send = (message) => socket.readyState === WebSocket.OPEN && socket.send(JSON.stringify(message));
  socket.on('message', (raw) => {
    let message;
    try { message = JSON.parse(raw.toString()); } catch { return; }
    const [type, ...rest] = message;
    console.log('MSG ' + type + ' ' + (rest[0] && typeof rest[0] === 'object' ? (rest[0].kind ?? '') : rest[0] ?? ''));
    if (type === 'EVENT') {
      const event = rest[0];
      if (!event || !event.id) return;
      if (!seen.has(event.id)) {
        seen.add(event.id);
        events.push(event);
        for (const client of wss.clients) {
          if (!client.subs) continue;
          for (const [subId, filters] of client.subs) {
            if (filters.some((filter) => matches(event, filter))) {
              client.send(JSON.stringify(['EVENT', subId, event]));
            }
          }
        }
      }
      send(['OK', event.id, true, '']);
    } else if (type === 'REQ') {
      const subId = rest[0];
      const filters = rest.slice(1);
      subs.set(subId, filters);
      socket.subs = subs;
      for (const event of events) {
        if (filters.some((filter) => matches(event, filter))) send(['EVENT', subId, event]);
      }
      send(['EOSE', subId]);
    } else if (type === 'CLOSE') {
      subs.delete(rest[0]);
    }
  });
  socket.on('close', () => subs.clear());
});
console.log('NOSTR_RELAY ws://' + host + ':' + port);
