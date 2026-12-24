import { placeButtons, fromCentre, SIZES } from './touch-plan.mjs';
import { shout } from './bindings.mjs';

const LOOK = `
:host { all: initial; position: fixed; inset: 0; pointer-events: none; z-index: 3; font: 600 13px/1 'Geist Pixel', ui-monospace, Menlo, monospace; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; -webkit-tap-highlight-color: transparent; }
[data-hit] { position: fixed; pointer-events: auto; touch-action: none; display: grid; place-items: center; }
[data-part="button"] { box-sizing: border-box; width: 100%; height: 100%; border-radius: 50%; display: grid; place-items: center; overflow: hidden; background: rgba(18,20,26,.5); border: 2px solid rgba(255,255,255,.55); color: #fff; text-align: center; }
[data-part="button"][data-pressed] { background: rgba(255,255,255,.35); }
[data-part="button"] img { width: 100%; height: 100%; object-fit: cover; }
[data-part="stick"] { position: fixed; box-sizing: border-box; width: 112px; height: 112px; border-radius: 50%; background: rgba(18,20,26,.32); border: 2px solid rgba(255,255,255,.4); }
[data-part="stick"][data-resting="fade"] { opacity: .45; }
[data-part="thumb"] { position: absolute; box-sizing: border-box; left: 32px; top: 32px; width: 44px; height: 44px; border-radius: 50%; background: rgba(255,255,255,.7); }
[data-part="pad"] { width: 100%; height: 100%; box-sizing: border-box; border-radius: 18px; display: grid; place-items: center; background: rgba(18,20,26,.32); border: 2px solid rgba(255,255,255,.4); color: #fff; }
`;
const isPicture = (icon) => /^(\/?cdn\/|https?:)/.test(icon);

export function makeTouch({ input, media, room, tell }) {
  const host = document.createElement('div');
  host.id = 'spawn6-touch';
  const root = host.attachShadow({ mode: 'open' }), sheet = document.createElement('style'), own = document.createElement('style'), part = document.createElement('div');
  sheet.textContent = LOOK;
  part.dataset.part = 'touch';
  root.append(sheet, own, part);
  host.hidden = true;
  let plan = null, sticks = [], pieces = [], said = null, words = {}, icons = {}, told = '';

  const el = (name) => { const its = document.createElement('div'); its.dataset.part = name; return its; };
  const hit = (box, child) => { const its = document.createElement('div'); its.dataset.hit = ''; Object.assign(its.style, { left: box.x + 'px', top: box.y + 'px', width: box.wide + 'px', height: box.tall + 'px' }); its.append(child); part.append(its); return its; };
  function follows(target, { down, move, up }) {
    let id = null;
    target.addEventListener('pointerdown', (event) => { if (id !== null) return; id = event.pointerId; target.setPointerCapture(id); event.preventDefault(); event.stopPropagation(); input.uses('touch'); down(event); });
    target.addEventListener('pointermove', (event) => { if (event.pointerId === id) { event.stopPropagation(); move?.(event); } });
    const ends = (event) => { if (event.pointerId === id) { id = null; event.stopPropagation(); up(event); } };
    target.addEventListener('pointerup', ends);
    target.addEventListener('pointercancel', ends);
    return () => { if (id !== null) { id = null; up(null); } };
  }
  const set = (axis, value) => { if (axis !== undefined) input.axis(axis, value); };

  function makeStick(spec, view) {
    const zone = spec.zone ?? 'left', wide = view.width * 0.45, top = view.height * 0.3;
    const pocket = { x: zone === 'left' ? 0 : view.width - wide, y: top, wide, tall: view.height - top };
    const plate = el('stick'), thumb = el('thumb'), half = SIZES.PLATE / 2, isFixed = spec.anchor === 'fixed';
    plate.append(thumb);
    plate.dataset.resting = spec.visibility ?? 'fade';
    const [safeTop, right, bottom, left] = view.safe;
    const rest = isFixed && spec.position
      ? { x: pocket.x + half + spec.position.x * Math.max(0, pocket.wide - SIZES.PLATE), y: pocket.y + half + spec.position.y * Math.max(0, pocket.tall - SIZES.PLATE) }
      : { x: zone === 'left' ? left + 88 : view.width - right - 88, y: view.height - bottom - 96 };
    const at = { ...rest };
    const put = (x, y) => { at.x = x; at.y = Math.max(safeTop + half, y); plate.style.left = at.x - half + 'px'; plate.style.top = at.y - half + 'px'; };
    put(rest.x, rest.y);
    const steer = (x, y) => {
      const to = fromCentre(x - at.x, y - at.y, SIZES.THROW, { steps: spec.quantize ?? 0 }), size = Math.min(1, Math.hypot(x - at.x, y - at.y) / SIZES.THROW), way = Math.atan2(y - at.y, x - at.x);
      thumb.style.transform = `translate(${Math.cos(way) * size * SIZES.THROW}px, ${Math.sin(way) * size * SIZES.THROW}px)`;
      thumb.toggleAttribute('data-live', to.size > 0);
      set(spec.x, to.x);
      set(spec.y, to.y);
    };
    part.append(plate);
    return {
      spec, isFixed,
      takes: (x, y) => (isFixed ? Math.hypot(x - at.x, y - at.y) <= half : x >= pocket.x && x <= pocket.x + pocket.wide && y >= pocket.y),
      down(x, y) { input.uses('touch'); if (!isFixed) put(x, y); plate.removeAttribute('data-resting'); steer(x, y); },
      move: steer,
      up() { thumb.style.transform = ''; thumb.removeAttribute('data-live'); set(spec.x, 0); set(spec.y, 0); put(rest.x, rest.y); plate.dataset.resting = spec.visibility ?? 'fade'; },
    };
  }

  function dress(face, spec) {
    const name = spec.action ?? spec.axis, word = words[name], icon = icons[name] !== undefined ? icons[name] : word === undefined ? spec.icon : null;
    const text = word ?? spec.label ?? shout(name);
    face.replaceChildren();
    face.setAttribute('aria-label', text);
    if (icon && isPicture(icon)) { const picture = document.createElement('img'); picture.alt = ''; picture.src = media(icon); face.append(picture); return; }
    face.textContent = icon || text;
    face.style.fontSize = icon ? '24px' : '';
    if (!icon) requestAnimationFrame(() => { const wide = face.scrollWidth, room = face.clientWidth; if (wide > room && wide > 0) face.style.fontSize = Math.max(8, Math.floor((13 * (room - 6)) / wide)) + 'px'; });
  }

  function makeButton({ button: spec, size, x, y, zone }) {
    const face = el('button');
    Object.assign(face.dataset, { size: spec.size ?? (size > 50 ? 'primary' : 'secondary'), zone });
    if (spec.action) face.dataset.action = spec.action;
    if (spec.role) face.dataset.role = spec.role;
    face.setAttribute('role', 'button');
    const reach = Math.max(0, 48 - size) / 2, target = hit({ x: x - reach, y: y - reach, wide: size + 2 * reach, tall: size + 2 * reach }, face);
    let from = null, aim = null;
    const lift = () => { face.removeAttribute('data-pressed'); };
    const stop = follows(target, {
      down(event) {
        face.dataset.pressed = '';
        from = [event.clientX, event.clientY];
        aim = null;
        if (spec.axis) set(spec.axis, 1); else if (!spec.drag) input.hold(spec.action, 't' + spec.action);
      },
      move(event) {
        if (!spec.drag) return;
        const dx = event.clientX - from[0], dy = event.clientY - from[1];
        if (aim === null && Math.hypot(dx, dy) < 8) return;
        aim = fromCentre(dx, dy, 64);
        set(spec.drag.x, aim.x);
        set(spec.drag.y, aim.y);
      },
      up(event) {
        lift();
        if (spec.axis) set(spec.axis, 0);
        else if (!spec.drag) input.free(spec.action, 't' + spec.action);
        else {
          set(spec.drag.x, 0);
          set(spec.drag.y, 0);
          if (event !== null && event.type !== 'pointercancel') input.pulse(spec.action, 't', aim === null ? undefined : { x: aim.x, y: aim.y, magnitude: aim.size });
        }
      },
    });
    return { spec, target, dress: () => { const name = spec.action ?? spec.axis; target.hidden = words[name] === null || (spec.action !== undefined && input.isShut(spec.action)); target.style.display = target.hidden ? 'none' : ''; dress(face, spec); }, stop };
  }

  function makePad(spec, view) {
    const zone = spec.zone ?? 'right', wide = Math.min(260, view.width * 0.36), tall = spec.y === undefined ? 88 : Math.min(200, view.height * 0.4), [, right, bottom, left] = view.safe;
    const face = el('pad'), box = { x: zone === 'left' ? left + 24 : view.width - right - 24 - wide, y: view.height - bottom - 24 - tall, wide, tall }, target = hit(box, face);
    let last = null;
    const level = (event) => { set(spec.x, Math.max(-1, Math.min(1, ((event.clientX - box.x) / wide) * 2 - 1))); if (spec.y) set(spec.y, Math.max(-1, Math.min(1, 1 - ((event.clientY - box.y) / tall) * 2))); };
    const drag = (event) => { if (spec.x) input.nudge(spec.x, (event.clientX - last[0]) / wide); if (spec.y) input.nudge(spec.y, (last[1] - event.clientY) / tall); last = [event.clientX, event.clientY]; };
    const isLevel = spec.mode !== 'relative';
    const stop = follows(target, { down(event) { last = [event.clientX, event.clientY]; if (isLevel) level(event); }, move: isLevel ? level : drag, up() { if (isLevel) { set(spec.x, 0); set(spec.y, 0); } } });
    const name = [spec.x, spec.y].find((axis) => words[axis] !== undefined);
    return { spec, target, stop, dress() { const word = words[spec.x] ?? words[spec.y]; target.style.display = name !== undefined && words[name] === null ? 'none' : ''; face.textContent = word ?? spec.label ?? ''; } };
  }

  function build() {
    for (const piece of pieces) piece.stop();
    for (const stick of sticks) stick.up();
    part.replaceChildren();
    sticks = [];
    pieces = [];
    if (plan === null) return;
    const view = room(), { surface } = plan;
    part.dataset.surface = plan.name;
    sticks = surface.sticks.filter((spec) => words[spec.x] !== null && words[spec.y] !== null).map((spec) => makeStick(spec, view));
    const { placed, dropped } = placeButtons(surface.buttons, view);
    pieces = [...placed.map(makeButton), ...(surface.pads ?? []).map((spec) => makePad(spec, view))];
    for (const piece of pieces) piece.dress();
    for (const button of dropped) tell(`inputs.touch: no room on this screen for ${button.action ?? button.axis}`);
  }
  return {
    host,
    get plan() { return plan; },
    get shown() { return !host.hidden; },
    show(is) { if (host.hidden === is) host.hidden = !is; if (!is) for (const stick of sticks) stick.up(); },
    wear(next, look = {}, css = '') {
      const key = JSON.stringify([next.name, next.surface]), dressing = JSON.stringify(look);
      if (own.textContent !== css) own.textContent = css;
      const isNew = said !== key;
      if (!isNew && told === dressing) return;
      const held = new Set(Object.keys(words).filter((name) => words[name] === null).concat(Object.keys(look.labels ?? {}).filter((name) => look.labels[name] === null)));
      told = dressing;
      words = look.labels ?? {};
      icons = look.icons ?? {};
      plan = next;
      if (isNew || sticks.some(({ spec }) => held.has(spec.x) || held.has(spec.y))) { said = key; for (const text of isNew ? next.diagnostics : []) tell(text); build(); }
      else for (const piece of pieces) piece.dress();
    },
    dress() { for (const piece of pieces) piece.dress(); },
    lay: build,
    stickAt: (x, y) => sticks.find((stick) => stick.takes(x, y)) ?? null,
  };
}
