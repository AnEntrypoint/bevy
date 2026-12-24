import { hostPlanet, inviteAddress, loadGame, releaseOnLeave, showNotice, webgl2Address } from './renderer.mjs';
import { showCatchingUp } from './boot.mjs';
import { copyInvite, ROOM_IS_OPEN, showInvite } from './invite.mjs';
import { offerToHost, SHOW_INVITE } from './host-room.mjs';
import { WireweaveTransport } from '../shell/net.mjs';
import { knownHost, rememberHost } from '../shell/host-key.mjs';
import { steady } from '../shell/steady-clock.mjs';
import { stopFrames } from './background-clock.js';
import { paceDrawing } from './gpu-pace.mjs';

const params = new URLSearchParams(location.search);
if (!params.get('relay') || !params.get('room')) {
  offerToHost(location.href);
  await new Promise(() => {});
}
const role = params.get('role') || 'joiner';
const BROADCAST = 0xffffffff;
const game = (window.__game = { role, peers: 0, sent: 0, received: 0, pumps: 0, errors: [], events: [], lobbyAction: (kind, arg = 0) => lobbyAction(kind, arg), lobbyTyped: (text) => lobbyTyped(text) });

const transport = new WireweaveTransport({ relay: params.get('relay'), room: params.get('room'), namespace: 'bevy-game', displayName: role });
for (const name of ['connected', 'peer-open', 'peer-close', 'peer-error', 'error']) {
  transport.session.addEventListener(name, (event) => {
    let detail = '';
    try { detail = JSON.stringify(event.detail === undefined ? null : event.detail).slice(0, 120); } catch (e) { detail = '?'; }
    game.events.push(name + ' ' + detail);
  });
}

const UNRELIABLE = 0x80000000;
const roomKey = 'bevy-game:' + params.get('room');
let hostNumber = 0;
const PUMP_MS = 8;
const CATCH_UP_EVERY_MS = 250;
let caughtUpAt = 0;
const QUIET_BACKLOG_BYTES = 4096;
const HOST_SILENT_MS = 1500;
let heardAt = performance.now();

const pump = () => {
  game.pumps += 1;
  const packed = netTake();
  const view = new DataView(packed.buffer, packed.byteOffset, packed.byteLength);
  let at = 0;
  while (at + 8 <= packed.length) {
    const peer = view.getUint32(at, true);
    const word = view.getUint32(at + 4, true);
    const loose = word >= UNRELIABLE;
    const length = loose ? word - UNRELIABLE : word;
    const bytes = packed.slice(at + 8, at + 8 + length);
    at += 8 + length;
    if (peer === BROADCAST) transport.sendAll(bytes);
    else if (loose) transport.sendUnreliable(peer, bytes);
    else transport.sendTo(peer, bytes);
    game.sent += 1;
  }
  for (const [peer, open] of transport.takeChanges()) netPeer(peer, open);
  for (const [from, bytes] of transport.drain()) {
    netPut(from, bytes);
    heardAt = performance.now();
    game.received += 1;
  }
  game.peers = transport.peerKeys.size;
  const host = netHost();
  if (host !== hostNumber) {
    hostNumber = host;
    const key = transport.keyFor(host);
    if (key && !rememberHost(roomKey, key)) game.events.push('host key kept only for this page');
  }
};

const peersNeedTheLine = () => {
  let joined = false;
  for (const { dc, dcUnreliable } of transport.session.peers.values()) {
    if ([dc, dcUnreliable].some((channel) => channel?.bufferedAmount > QUIET_BACKLOG_BYTES)) return true;
    joined ||= dc?.readyState === 'open';
  }
  return joined && role !== 'host' && performance.now() - heardAt > HOST_SILENT_MS;
};

function showLoss(message) {
  game.errors.push('graphics device lost: ' + message);
  showNotice('renderer-lost', 'This page lost its graphics device. You host this match: it goes on for the other players while this page stays open, and reloading ends it.');
}

function onLost(message) {
  if (role === 'host') showLoss(message);
  else location.replace(webgl2Address(location.href));
}

const note = (error) => game.errors.push(String(error && error.stack ? error.stack : error));
let line = null;
const openLine = () => { line = transport.connect().catch(note); };
const leaveRoom = () => transport.leave().catch(note);
window.addEventListener('pagehide', leaveRoom);
releaseOnLeave({ reopens: true, stop: stopFrames });
let drawingRests = false;
if (params.get('gpupace') !== '0') {
  paceDrawing((rests) => {
    drawingRests = rests;
    applyRenderVisibility();
  });
}
if (role !== 'host') openLine();
const loaded = await loadGame({ onLost }).catch(async (error) => {
  await line;
  await leaveRoom();
  throw error;
});
const { game: page, pack } = loaded;
const openPlanet = await hostPlanet({ ...loaded, busy: peersNeedTheLine });
game.invite = inviteAddress(location.href, pack);
const { start_networked: startNetworked, net_take: netTake, net_put: netPut, net_peer: netPeer, net_host: netHost, net_remember_host: netRememberHost, lobby_action: lobbyAction, lobby_typed: lobbyTyped, set_render_hidden: setRenderHidden, offer_invite: offerInvite, invite_at: inviteAt, invite_copied: inviteCopied, catching_up: catchingUp } = page;
if (game.invite) {
  if (role === 'host' && location.hash === SHOW_INVITE) {
    showInvite(game.invite, ROOM_IS_OPEN);
    history.replaceState(null, '', location.pathname + location.search);
  }
  offerInvite();
  document.getElementById('bevy-canvas').addEventListener('click', ({ offsetX, offsetY }) => {
    if (inviteAt(offsetX, offsetY)) copyInvite(game.invite, { copied: inviteCopied });
  });
}
const applyRenderVisibility = () => {
  try {
    setRenderHidden(drawingRests || document.hidden || new URLSearchParams(location.search).has('hidden-sim'));
  } catch (error) {
    game.errors.push(String(error && error.stack ? error.stack : error));
  }
};
applyRenderVisibility();
const known = role === 'host' ? null : knownHost(roomKey);
if (known) {
  hostNumber = transport.idFor(known);
  netRememberHost(hostNumber);
}
document.addEventListener('visibilitychange', applyRenderVisibility);
if (role === 'host') openLine();
const tellHowFar = () => {
  if (performance.now() - caughtUpAt < CATCH_UP_EVERY_MS) return;
  caughtUpAt = performance.now();
  showCatchingUp(catchingUp());
};
steady(() => {
  try {
    pump();
    tellHowFar();
  } catch (error) {
    game.errors.push(String(error && error.stack ? error.stack : error));
  }
}, PUMP_MS);
try {
  startNetworked(role);
} catch (error) {
  if (!String(error).includes('Using exceptions for control flow')) game.errors.push(String(error));
}
document.body.dataset.appReady = 'true';
openPlanet();
