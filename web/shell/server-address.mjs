import { SERVER_URL } from './server-config.mjs';

export function serverAddress(search = globalThis.location?.search ?? '', config = SERVER_URL) {
  return new URLSearchParams(search).get('server') || config || null;
}
