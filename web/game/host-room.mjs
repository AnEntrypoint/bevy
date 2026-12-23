import { GAMES, gameOf } from './renderer.mjs';

const HOME_RELAY = 'wss://relay.primal.net';
const ROOM_BYTES = 8;
export const SHOW_INVITE = '#invite';

const freshRoom = () => [...crypto.getRandomValues(new Uint8Array(ROOM_BYTES))].map((byte) => byte.toString(16).padStart(2, '0')).join('');

export function hostAddress(href, game, room = freshRoom()) {
  const address = new URL(href);
  const relay = address.searchParams.get('relay') || HOME_RELAY;
  const renderer = address.searchParams.get('renderer');
  address.search = new URLSearchParams({ role: 'host', relay, room, game, ...(renderer && { renderer }) }).toString();
  address.hash = SHOW_INVITE;
  return address.href;
}

export function hostChoices(href) {
  const { search } = new URL(href);
  const asked = new URLSearchParams(search).has('game') ? gameOf(search) : null;
  return (asked ? [asked] : Object.keys(GAMES)).map((game) => ['Host ' + GAMES[game], hostAddress(href, game)]);
}

export function offerToHost(href) {
  const box = document.createElement('main');
  box.id = 'host-room';
  box.style.cssText = 'position:fixed;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:16px;background:#06090f;color:#e6e9ef;font:18px system-ui,sans-serif;text-align:center;z-index:10';
  const heading = document.createElement('h1');
  heading.textContent = 'Play with friends';
  const help = document.createElement('p');
  help.textContent = 'Host a room and send its invite link, or open the invite link of a room to join it.';
  box.append(heading, help);
  for (const [text, address] of hostChoices(href)) {
    const button = document.createElement('button');
    button.textContent = text;
    button.style.cssText = 'padding:12px 28px;font:inherit;cursor:pointer';
    button.addEventListener('click', () => location.assign(address));
    box.append(button);
  }
  document.body.append(box);
}
