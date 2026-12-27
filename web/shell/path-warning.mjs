import { DIRECT_ROUNDS, hasTurn } from '../vendor/wireweave/src/direct.js';

const WARNING = 'position:fixed;left:0;right:0;top:0;z-index:2147483647;pointer-events:none;padding:16px 24px;background:#b3121f;color:#fff;border-bottom:4px solid #ffd21f;font:700 20px system-ui,sans-serif;text-align:center';
const QUIET = 'position:fixed;left:8px;bottom:8px;z-index:2147483646;pointer-events:none;padding:4px 8px;background:#06090fcc;color:#9aa4b8;font:12px system-ui,sans-serif';
const UNKNOWN = 'every direct attempt failed';
const UNANSWERED = 'the other side has not answered';
const CHECK_MS = 3000;

const players = (count) => (count === 1 ? '1 player' : count + ' players');

export function warningText(turn, lost, hasRelay) {
  const lines = [];
  if (turn.length) lines.push('WARNING: no direct connection. Game traffic with ' + players(turn.length) + ' goes through a TURN relay server, which adds delay. Still trying to connect directly.');
  const relay = hasRelay ? 'and the TURN relay server did not carry it.' : 'no other player could pass the traffic on.';
  if (lost.length) lines.push('WARNING: cannot connect to ' + players(lost.length) + '. No direct connection could be made' + (hasRelay ? ' ' : ', ') + relay);
  if (lines.length) lines.push('Why: ' + [...new Set([...turn, ...lost].map((why) => why || UNKNOWN))].join('; '));
  return lines.join('\n');
}

export const forwardedText = (count) => (count ? players(count) + ' reached through another player' : '');

function shown(page, id, style, text) {
  let node = page.getElementById(id);
  if (!text) {
    node?.remove();
    return;
  }
  if (!node) {
    node = page.createElement('div');
    node.id = id;
    node.setAttribute('role', id === 'path-warning' ? 'alert' : 'status');
    node.style.cssText = style + ';white-space:pre-line';
    page.body.append(node);
  }
  if (node.textContent !== text) node.textContent = text;
}

export function watchPaths(session, { page = globalThis.document, log = (text) => console.warn(text), every = setInterval } = {}) {
  const lost = new Map();
  const logged = new Set();
  const render = () => {
    const paths = session.peerPaths();
    const turn = paths.filter(({ path }) => path === 'turn');
    for (const { peerPubkey, path } of paths) if (path !== 'none') lost.delete(peerPubkey);
    for (const { peerPubkey, why } of turn) {
      if (logged.has(peerPubkey)) continue;
      logged.add(peerPubkey);
      log('bevy: traffic with ' + peerPubkey.slice(0, 8) + ' is relayed by TURN, direct failed: ' + (why || UNKNOWN));
    }
    for (const peerPubkey of logged) if (!turn.some((each) => each.peerPubkey === peerPubkey)) logged.delete(peerPubkey);
    if (!page?.body) return;
    shown(page, 'path-warning', WARNING, warningText(turn.map(({ why }) => why), [...lost.values()], hasTurn(session.iceServers)));
    shown(page, 'path-forwarded', QUIET, forwardedText(paths.filter(({ path }) => path === 'forwarded').length));
  };
  const lose = (peerPubkey) => {
    const { why } = session.peerPath(peerPubkey);
    if (why === UNANSWERED || lost.get(peerPubkey) === why) return;
    lost.set(peerPubkey, why);
    log('bevy: no direct connection with ' + peerPubkey.slice(0, 8) + (hasTurn(session.iceServers) ? ' and no relayed one yet' : '') + ', direct failed: ' + (why || UNKNOWN));
    render();
  };
  const check = () => {
    for (const [peerPubkey, { pc }] of session.peers) {
      const { routes } = session.links;
      if ((routes.turnAllowed(peerPubkey) || routes.rounds(peerPubkey) >= DIRECT_ROUNDS) && pc?.remoteDescription && session.peerPath(peerPubkey).path === 'none') lose(peerPubkey);
    }
  };
  every(check, CHECK_MS)?.unref?.();
  session.addEventListener('peer-path', render);
  session.addEventListener('peer-error', ({ detail }) => {
    if (detail.stage === 'route') lose(detail.peerPubkey);
  });
  session.addEventListener('participants', () => {
    if (!lost.size) return;
    for (const peerPubkey of lost.keys()) if (!session.participants.has('nostr-' + peerPubkey.slice(0, 12))) lost.delete(peerPubkey);
    render();
  });
  session.addEventListener('disconnected', () => {
    lost.clear();
    render();
  });
}
