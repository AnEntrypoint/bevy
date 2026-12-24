import { mediaIn } from './hud.mjs';

const EVERY = 100, FEW = 10, CLOSE = 0.02;
const esc = (text) => String(text ?? '').replace(/[&<>"']/g, (mark) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[mark]);
const plain = (_, tag) => `<style>.name{font:12px/1 'Geist Pixel',ui-monospace,monospace;color:#fff;white-space:nowrap;padding:4px 6px;text-shadow:0 0 3px #000,0 1px 2px #000;opacity:var(--opacity)}</style><div class="name" style="--opacity:${tag.opacity}">${tag.name}</div>`;

export function factsOf(row, { distance, few, earshot, hot }) {
  const data = row.data ?? {}, name = data.displayName ?? data.name ?? '', handle = data.username ?? data.handle ?? '';
  const near = few || distance <= earshot;
  return {
    id: row.id, name: esc(name), handle: handle !== '' && handle !== name ? esc(handle) : null, face: data.avatarUrl ? esc(data.avatarUrl) : null,
    said: data.said?.text ? { text: esc(data.said.text), until: Number(data.said.until) || 0 } : null, named: name !== '', earshot: near, talking: data.talking === true, muted: data.muted === true, mutual: false, dnd: false, agent: data.isAgent === true,
    doing: null, hot, party: false, guild: false, ring: null, opacity: near ? 1 : 0.55, depth: few ? 0 : Math.round(Math.min(1, distance / (earshot * 2)) * 50) / 50, distance: Math.round(distance * 2) / 2,
  };
}

export function makeTags({ world, media, fault, project, earshot, script }) {
  const layer = document.createElement('div'), tags = new Map(), head = new Float64Array(3), mine = new Float64Array(7);
  layer.id = 'spawn6-tags';
  let render = plain, players = [], lastAt = -1e9, isDirty = true;
  if (script !== null) script.load().then((module) => { if (typeof module.default !== 'function') throw new Error('a name tag script exports a default function (ctx, tag) => html'); render = module.default; isDirty = true; }).catch((error) => fault(script.path, error));

  function drop(id) { tags.get(id)?.host.remove(); tags.delete(id); }
  function draw(tag, facts) {
    const key = JSON.stringify(facts);
    if (!isDirty && key === tag.key && tag.seen !== null && !tag.seen.moved()) return;
    tag.key = key;
    let html = '';
    try {
      const told = world.reading(world.localPlayer(), (ctx) => render(ctx, facts), tag.seen ?? undefined);
      tag.seen = told.seen;
      html = String(told.value ?? '');
    } catch (error) { fault(script?.path ?? 'the name tag', error); }
    if (html === tag.html) return;
    tag.html = html;
    tag.morph(html === '' ? '' : mediaIn(html, media));
  }
  return {
    layer,
    dirty() { isDirty = true; },
    roll(rows) { players = rows; for (const id of tags.keys()) if (!rows.some((row) => row.id === id)) drop(id); },
    paint(ms, morph) {
      if (players.length === 0) return;
      const self = world.localPlayer();
      if (self === null) return;
      const isDue = isDirty || ms - lastAt >= EVERY;
      if (isDue) { lastAt = ms; world.poseOf(self, mine, true); }
      let hot = null, nearest = 0.12;
      for (const row of players) {
        let tag = tags.get(row.id);
        if (tag === undefined) {
          const host = document.createElement('div'), root = host.attachShadow({ mode: 'open' });
          tag = { host, root, key: '', html: '', seen: null, x: NaN, y: NaN, isShown: false, isHot: false, far: 0, morph: (html) => morph(root, html) };
          host.style.display = 'none';
          layer.append(host);
          tags.set(row.id, tag);
        }
        let isShown = world.headOf(row, head) !== false && row.data?.visible !== false;
        const [x, y, z] = head;
        isShown = isShown && project(x, y + 0.12, z, head);
        if (isShown !== tag.isShown) { tag.isShown = isShown; tag.host.style.display = isShown ? '' : 'none'; }
        if (isShown) {
          const off = Math.hypot((head[0] / innerWidth) * 2 - 1, (head[1] / innerHeight) * 2 - 1);
          if (off < nearest) { nearest = off; hot = tag; }
          if (!(Math.abs(head[0] - tag.x) <= 0.25 && Math.abs(head[1] - tag.y) <= 0.25)) { tag.x = head[0]; tag.y = head[1]; tag.host.style.translate = `calc(${head[0].toFixed(1)}px - 50%) calc(${head[1].toFixed(1)}px - 100%)`; }
          if (Math.abs(head[2] - tag.far) > CLOSE * tag.far) { tag.far = head[2]; tag.host.style.zIndex = Math.max(0, 10000 - Math.round(head[2] * 10)); }
        }
        if (isDue && isShown) draw(tag, factsOf(row, { distance: Math.hypot(x - mine[0], y - mine[1], z - mine[2]), few: players.length < FEW, earshot, hot: tag.isHot }));
      }
      for (const tag of tags.values()) tag.isHot = tag === hot;
      if (isDue) isDirty = false;
    },
    get size() { return tags.size; },
  };
}
