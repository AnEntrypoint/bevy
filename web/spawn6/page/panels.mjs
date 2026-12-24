import { makeUtilities, BASE } from './utilities.mjs';
import { inlineFace, familyOf, names as faceNames, dataOf } from './fonts.mjs';
import { bringsBlob } from '../../spawn/device/lasting.mjs';

const LARGEST = 2048, AT_ONCE = 2;
const FILTERS = {
  pad: (value, wide = 2) => String(value ?? '').padStart(Number(wide), '0'), fixed: (value, digits = 0) => (Number(value) || 0).toFixed(Number(digits)), upper: (value) => String(value ?? '').toUpperCase(), lower: (value) => String(value ?? '').toLowerCase(),
  round: (value) => Math.round(Number(value) || 0), floor: (value) => Math.floor(Number(value) || 0), ceil: (value) => Math.ceil(Number(value) || 0), abs: (value) => Math.abs(Number(value) || 0), percent: (value) => Math.round((Number(value) || 0) * 100) + '%', time: (value) => { const s = Math.max(0, Math.floor(Number(value) || 0)); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0'); },
  default: (value, other = '') => value ?? other, json: (value) => JSON.stringify(value),
};
const esc = (text) => String(text ?? '').replace(/[&<>"]/g, (mark) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[mark]);
const at = (data, path) => path.split('.').reduce((value, key) => value?.[key], data);
const ARG = /"([^"]*)"|'([^']*)'|(\S+)/g;

export function readPanel(text) {
  const parts = [], reads = new Set();
  let from = 0;
  for (const its of text.matchAll(/\{\{([^]*?)\}\}/g)) {
    const [path, ...filters] = its[1].split('|').map((part) => part.trim());
    const isNot = path.startsWith('!'), name = isNot ? path.slice(1).trim() : path;
    if (!/^[\w$][\w$.-]*$/.test(name)) throw new Error(`{{${its[1]}}}: a panel reads a field such as {{ state.score }}`);
    const steps = filters.map((said) => { const [filter, ...args] = [...said.matchAll(ARG)].map((m) => m[1] ?? m[2] ?? m[3]); if (!FILTERS[filter]) throw new Error(`{{${its[1]}}}: there is no filter "${filter}"`); return [FILTERS[filter], args]; });
    parts.push(text.slice(from, its.index), { name, isNot, steps });
    reads.add(name);
    from = its.index + its[0].length;
  }
  parts.push(text.slice(from));
  return { parts, reads: [...reads] };
}
export function fillPanel(panel, data) {
  const text = panel.parts.map((part) => { if (typeof part === 'string') return part; let value = at(data, part.name); if (part.isNot) value = !value; for (const [filter, args] of part.steps) value = filter(value, ...args); return esc(value); }).join('');
  return text.replace(/\s(disabled|hidden|checked)=(["'])(.*?)\2/g, (_, name, mark, value) => (value === '' || value === 'false' || value === '0' ? '' : ` ${name}=""`));
}
const metresOf = (said) => { const its = /^\s*([\d.]+)\s*(mm|cm|m|px)?\s*$/.exec(said ?? ''); return its === null ? null : Number(its[1]) * { mm: 0.001, cm: 0.01, m: 1, px: 0.001 }[its[2] ?? 'm']; };

export function makePanels({ world, media, font, fault, changed: tellChange }) {
  const panels = new Map(), waiting = [], pictures = new Map(), host = document.createElement('div'), room = host.attachShadow({ mode: 'open' });
  host.setAttribute('aria-hidden', 'true');
  host.style.cssText = 'position:fixed;left:0;top:0;visibility:hidden;pointer-events:none;contain:strict;width:0;height:0;overflow:hidden';
  let running = 0;

  const inline = (ref) => {
    if (!pictures.has(ref)) pictures.set(ref, bringsBlob(media(ref)).then(({ blob }) => blob ?? Promise.reject(new Error(ref + ' is not on the site'))).then(dataOf).catch((error) => { fault('a panel', error); return 'data:,'; }));
    return pictures.get(ref);
  };
  async function carried(html) {
    const found = [...new Set([...html.matchAll(/(?:src=["']|url\(["']?)(\/?cdn\/[^"')]+)/g)].map((its) => its[1]))];
    for (const ref of found) html = html.split(ref).join(await inline(ref));
    return html;
  }
  async function draw(panel) {
    const { row } = panel, version = panel.version, filled = fillPanel(panel.read, row.data);
    if (filled === panel.filled) return;
    const html = await carried(filled), utilities = makeUtilities();
    utilities.learn(html);
    const used = faceNames.filter((name) => name === font || html.includes(name)), type = (await Promise.all(used.map(inlineFace))).join('');
    if (!panels.has(row.num) || panel.version !== version) return;
    const css = `${type}@layer base,utilities;@layer base{${BASE}.sheet{font-family:${familyOf(font)};font-size:16px;line-height:1.5;color:#fff}}@layer utilities{${utilities.text()}}`;
    const box = document.createElement('div'), sheet = document.createElement('style');
    sheet.textContent = css;
    box.className = 'sheet';
    box.innerHTML = html;
    const first = box.firstElementChild, metres = metresOf(first?.getAttribute('width'));
    box.style.cssText = 'position:absolute;left:0;top:0;' + (metres === null ? 'width:max-content' : `width:${Math.round(metres * 1000)}px`);
    if (type !== '') await Promise.all(used.map((name) => document.fonts.load(`16px '${name}'`).catch(() => {})));
    const holder = document.createElement('div');
    holder.append(sheet, box);
    room.append(holder);
    await Promise.all([...box.querySelectorAll('img')].map((image) => image.decode().catch(() => {})));
    const wide = Math.max(1, Math.ceil(box.offsetWidth)), tall = Math.max(1, Math.ceil(box.offsetHeight)), base = box.getBoundingClientRect();
    panel.spots = [...box.querySelectorAll('[id]')].filter((el) => el.matches('button,a,[role=button],input,[data-interactive]')).map((el) => { const r = el.getBoundingClientRect(); return { id: el.id, off: el.disabled === true, x: (r.x - base.x) / wide, y: (r.y - base.y) / tall, wide: r.width / wide, tall: r.height / tall }; });
    const body = new XMLSerializer().serializeToString(box).replace(/<!\[CDATA\[|\]\]>/g, '');
    holder.remove();
    const scale = Math.min(1, LARGEST / Math.max(wide, tall)), width = Math.max(1, Math.round(wide * scale)), height = Math.max(1, Math.round(tall * scale));
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${wide} ${tall}"><foreignObject width="${wide}" height="${tall}"><div xmlns="http://www.w3.org/1999/xhtml"><style>${css.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</style>${body}</div></foreignObject></svg>`;
    const image = new Image();
    image.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
    await image.decode();
    if (!panels.has(row.num) || panel.version !== version) return;
    const { said } = panel;
    if (said.canvas.width !== width || said.canvas.height !== height) { said.canvas.width = width; said.canvas.height = height; }
    const pen = said.canvas.getContext('2d');
    pen.clearRect(0, 0, width, height);
    pen.drawImage(image, 0, 0, width, height);
    Object.assign(said, { width, height, metres: metres ?? wide / 1000, facing: first?.getAttribute('facing') ?? null, face: first?.getAttribute('face') ?? null, emissive: first?.hasAttribute('emissive') === true, serial: said.serial + 1 });
    panel.filled = filled;
    tellChange(row);
  }
  function next() {
    while (running < AT_ONCE && waiting.length > 0) {
      const panel = waiting.shift();
      panel.isWaiting = false;
      running += 1;
      draw(panel).catch((error) => fault(`the ui of ${panel.row.id}`, error)).finally(() => { running -= 1; next(); });
    }
  }
  const ask = (panel) => { panel.version += 1; if (!panel.isWaiting) { panel.isWaiting = true; waiting.push(panel); } queueMicrotask(next); };
  function set(row) {
    const text = row.data?.ui;
    if (typeof text !== 'string' || text === '') { panels.delete(row.num); return; }
    let panel = panels.get(row.num);
    if (panel?.text === text && panel.row === row) return;
    try {
      const read = readPanel(text);
      panel = { row, text, read, version: 0, filled: null, spots: [], isWaiting: false, said: panel?.said ?? { canvas: document.createElement('canvas'), width: 0, height: 0, metres: 0, facing: null, face: null, emissive: false, serial: 0 } };
      panels.set(row.num, panel);
      ask(panel);
    } catch (error) { panels.delete(row.num); fault(`the ui of ${row.id}`, error); }
  }
  return {
    host,
    of: (num) => { const said = panels.get(num)?.said; return said === undefined || said.serial === 0 ? null : said; },
    set,
    drop(row) { panels.delete(row.num); },
    changed(row, path) { const panel = panels.get(row.num); if (panel !== undefined && panel.read.reads.some((name) => name === path || name.startsWith(path + '.') || path.startsWith(name + '.'))) ask(panel); },
    spot(row, u, v) { return panels.get(row.num)?.spots.findLast((spot) => u >= spot.x && u <= spot.x + spot.wide && v >= spot.y && v <= spot.y + spot.tall) ?? null; },
    press(row, u, v) {
      const spot = this.spot(row, u, v);
      if (spot === null || spot.off) return false;
      world.hear({ name: 'ui:' + spot.id, payload: { by: world.localPlayer()?.id }, sourceId: row.id, to: row.id });
      return true;
    },
    get size() { return panels.size; },
    get busy() { return running + waiting.length; },
  };
}
