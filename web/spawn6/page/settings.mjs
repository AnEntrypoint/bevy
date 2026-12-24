import { own, volumes, heard, setOwn } from '../../spawn/device/me.mjs';
import { menu, toast } from '../../spawn/device/shell.mjs';
import { shout, keyWord } from './bindings.mjs';

const QUALITY = 'spawn6-quality', LEVELS = ['low', 'medium', 'high'];
const kept = (key) => { try { return localStorage.getItem(key); } catch { return null; } };
const keep = (key, value) => { try { if (value === null) localStorage.removeItem(key); else localStorage.setItem(key, value); } catch {} };

export function deviceOf({ touches = navigator.maxTouchPoints > 0, coarse = matchMedia('(pointer: coarse)').matches, wide = screen.width, high = screen.height, ratio = devicePixelRatio, cores = navigator.hardwareConcurrency ?? 4 } = {}) {
  const least = Math.min(wide, high), is = coarse && touches ? (least < 600 ? 'mobile' : 'tablet') : 'desktop';
  return { class: is, coarse, pixelRatio: ratio, orientation: wide >= high ? 'landscape' : 'portrait', cores };
}
export const qualityFor = (device) => (device.class === 'mobile' ? 'low' : device.class === 'tablet' || device.cores <= 4 ? 'medium' : 'high');

export function makeSettings({ id, device, policy = {}, input, inputs }) {
  const hearers = new Set(), slot = `spawn6:${id}:keys`, { defaults = {}, caps = {} } = policy;
  let rebound = {}, quality = null;
  const levelOf = () => { const said = kept(QUALITY); return LEVELS.includes(said) ? said : null; };
  quality = levelOf();
  try { rebound = JSON.parse(kept(slot) ?? '{}') ?? {}; } catch {}
  const chosen = (name) => { try { return JSON.parse(kept('spawn-player') ?? '{}')?.[name]; } catch { return undefined; } };
  let quiet = {};
  const refresh = () => { quiet = { motion: chosen('reduceMotion') === undefined && defaults.accessibility?.reduceMotion === true, flashing: chosen('reduceFlashing') === undefined && defaults.accessibility?.reduceFlashing === true }; };
  refresh();
  const settings = {
    get lookSensitivity() { return caps.controls?.lookSensitivity === false ? 1 : own.lookSensitivity; },
    get invertY() { return caps.controls?.invertY === false ? false : own.invertY; },
    get fov() { return own.fov || undefined; },
    get reduceMotion() { return own.reduceMotion || quiet.motion; },
    get reduceFlashing() { return own.reduceFlashing || quiet.flashing; },
    get quality() { return quality ?? qualityFor(device()); },
    get volumes() { return volumes(); },
  };
  const tell = () => { refresh(); quality = levelOf(); for (const hear of hearers) hear(settings); };
  heard(tell);
  let panel = null;
  function show() {
    if (panel === null) { panel = document.createElement('dialog'); panel.id = 'spawn6-panel'; panel.addEventListener('click', (event) => { if (event.target === panel) panel.close(); }); document.getElementById('spawn-shell').append(panel); }
    const el = (tag, text, more = {}) => Object.assign(document.createElement(tag), { textContent: text, ...more });
    const head = document.createElement('header'), body = document.createElement('div'), line = (label, field) => { const row = document.createElement('label'); row.append(el('span', label), field); return row; };
    head.append(el('h1', 'Controls and picture'), el('button', 'Close', { type: 'button', onclick: () => panel.close() }));
    const pick = document.createElement('select');
    pick.append(new Option('Set for this device', ''), new Option('Low', 'low'), new Option('Medium', 'medium'), new Option('High', 'high'));
    pick.value = kept(QUALITY) ?? '';
    pick.onchange = () => { keep(QUALITY, pick.value || null); tell(); };
    body.append(line('Picture quality', pick));
    for (const action of input.bound.actions) {
      if ((action.codes.length === 0 && action.button < 0 && action.notch === 0) || input.isShut(action.name)) continue;
      const button = el('button', input.labelOf('actions', action.name) ?? '', { type: 'button' });
      button.onclick = () => {
        button.textContent = 'Press a key';
        const hear = (event) => {
          event.preventDefault();
          event.stopPropagation();
          removeEventListener('keydown', hear, true);
          if (event.code !== 'Escape' && event.code !== 'Tab') { rebound = { ...rebound, [action.name]: [event.code] }; keep(slot, JSON.stringify(rebound)); input.bind(inputs(), rebound); tell(); }
          show();
        };
        addEventListener('keydown', hear, true);
      };
      body.append(line(shout(action.name), button));
    }
    if (Object.keys(rebound).length > 0) body.append(el('button', 'Back to the game\'s own keys', { type: 'button', onclick: () => { rebound = {}; keep(slot, null); input.bind(inputs(), rebound); tell(); show(); } }));
    panel.replaceChildren(head, body);
    if (!panel.open) panel.showModal();
  }
  menu.add('Controls and picture', show);
  return { settings, get rebound() { return rebound; }, on(hear) { hearers.add(hear); return () => hearers.delete(hear); }, show, get open() { return panel?.open === true; }, setOwn, toast, keyWord };
}
