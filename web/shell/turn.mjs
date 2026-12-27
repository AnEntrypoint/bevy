import { TURN_CONFIG } from './turn-config.mjs';

const isRelay = (url) => /^turns?:/.test(url);

export function turnServers(search = globalThis.location?.search ?? '', config = TURN_CONFIG, warn = (text) => console.warn(text)) {
  const query = new URLSearchParams(search);
  const urls = query.getAll('turnserver').flatMap((each) => each.split(',')).filter(Boolean);
  if (!urls.length) return config;
  const [username, credential] = [query.get('turnuser'), query.get('turnpass')];
  if (username && credential && urls.every(isRelay)) return [{ urls, username, credential }];
  warn('bevy: the TURN server in the address is ignored: it needs turnserver=turn:host:port, turnuser and turnpass');
  return config;
}
