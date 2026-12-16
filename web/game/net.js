import init, { start_networked as startNetworked, net_take as netTake, net_put as netPut, lobby_action as lobbyAction, set_render_hidden as setRenderHidden } from './bevy-game-wasm.js';
import { WireweaveTransport } from '../shell/net.mjs';
import { setBackgroundTick } from './background-clock.js';

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'joiner';
const BROADCAST = 0xffffffff;
const game = (window.__game = { role, peers: 0, sent: 0, received: 0, pumps: 0, errors: [], events: [], lobbyAction: (kind, arg = 0) => lobbyAction(kind, arg) });

const transport = new WireweaveTransport({ relay: params.get('relay'), room: params.get('room'), namespace: 'bevy-game', displayName: role });
for (const name of ['connected', 'peer-open', 'peer-close', 'peer-error', 'error']) {
  transport.session.addEventListener(name, (event) => {
    let detail = '';
    try { detail = JSON.stringify(event.detail === undefined ? null : event.detail).slice(0, 120); } catch (e) { detail = '?'; }
    game.events.push(name + ' ' + detail);
  });
}

const pump = () => {
  game.pumps += 1;
  const packed = netTake();
  const view = new DataView(packed.buffer, packed.byteOffset, packed.byteLength);
  let at = 0;
  while (at + 8 <= packed.length) {
    const peer = view.getUint32(at, true);
    const length = view.getUint32(at + 4, true);
    const bytes = packed.slice(at + 8, at + 8 + length);
    at += 8 + length;
    if (peer === BROADCAST) transport.sendAll(bytes);
    else transport.sendTo(peer, bytes);
    game.sent += 1;
  }
  for (const [from, bytes] of transport.drain()) {
    netPut(from, bytes);
    game.received += 1;
  }
  game.peers = transport.peerKeys.size;
};

await init();
const applyRenderVisibility = () => {
  try {
    setRenderHidden(document.hidden || new URLSearchParams(location.search).has('hidden-sim'));
  } catch (error) {
    game.errors.push(String(error && error.stack ? error.stack : error));
  }
};
applyRenderVisibility();
document.addEventListener('visibilitychange', applyRenderVisibility);
transport.connect().catch((error) => game.errors.push(String(error && error.stack ? error.stack : error)));
setBackgroundTick(() => {
  try {
    pump();
  } catch (error) {
    game.errors.push(String(error && error.stack ? error.stack : error));
  }
});
setInterval(() => {
  try {
    pump();
  } catch (error) {
    game.errors.push(String(error && error.stack ? error.stack : error));
  }
}, 5);
try {
  startNetworked(role);
} catch (error) {
  if (!String(error).includes('Using exceptions for control flow')) game.errors.push(String(error));
}
document.body.dataset.appReady = 'true';
