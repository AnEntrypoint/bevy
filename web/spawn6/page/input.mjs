import { compile, labelOf, OS_BITS } from './bindings.mjs';

const NOTCH = 100, HARD_NOTCH = 40, WHEEL_REST = 200, MOST_EDGES = 8;
const ENGINE = ['lookX', 'lookY', 'aimYawSin', 'aimYawCos', 'aimPitchN', 'camPosX', 'camPosY', 'camPosZ', 'pointerOriginX', 'pointerOriginY', 'pointerOriginZ', 'pointerDirX', 'pointerDirY', 'pointerDirZ', 'touchTwist', 'pointerLocked'];
const NOTHING = Object.freeze({});
const clamp = (value) => (value < -1 ? -1 : value > 1 ? 1 : value);

export function curved(value, rest) {
  const size = Math.abs(value);
  return size <= rest ? 0 : (Math.sign(value) * Math.min(1, (size - rest) / (1 - rest)));
}

export function makeInput({ now = () => performance.now(), tell = () => {} } = {}) {
  const state = { axes: {}, actions: {}, held: {}, pressed: {}, released: {}, pressedAt: {}, actionData: NOTHING, pointer: { x: 0, y: 0, ndcX: 0, ndcY: 0, overUi: false } };
  const down = new Set(), buttons = new Set(), tapped = new Set(), shut = new Set(), told = new Set();
  const acts = new Map(), busy = [], lit = [], nudged = new Map();
  let bound = compile({}), os = 0;
  let mouseX = 0, mouseY = 0, wheelX = 0, wheelY = 0, notches = 0, wheelAt = -1e9, twist = 0, lost = false;
  let surface = 'keyboard', serial = 0, layout = null, moved = false, stirred = false, heldCount = 0;
  const sent = new Map(), sticks = new Float64Array(8), padDown = new Set();
  const once = (text) => { if (!told.has(text)) { told.add(text); tell(text); } };

  const actOf = (name) => {
    let act = acts.get(name);
    if (act === undefined) { act = { name, sources: new Set(), edges: [], isHeld: false }; acts.set(name, act); }
    return act;
  };
  function edge(act, isDown, data) {
    if (act.edges.length >= MOST_EDGES) act.edges.splice(0, 2);
    act.edges.push({ isDown, data, at: now() });
    if (!busy.includes(act)) busy.push(act);
    stirred = true;
  }
  function hold(name, source, data) {
    if (shut.has(name)) return;
    const act = actOf(name);
    if (act.sources.size === 0) edge(act, true, data);
    act.sources.add(source);
  }
  function free(name, source, data) {
    const act = acts.get(name);
    if (act === undefined || !act.sources.delete(source) || act.sources.size > 0) return;
    edge(act, false, data);
  }
  function pulse(name, source, data) {
    if (shut.has(name)) return;
    const act = actOf(name);
    if (act.sources.size > 0) { edge(act, false, undefined); edge(act, true, data); return; }
    edge(act, true, data);
    edge(act, false, undefined);
  }
  const allows = (action, isOs) => (isOs || (os & 14 & ~action.os) === 0) && (os & action.os) === action.os && action.with.every(([is, of]) => (is === 'mouse' ? buttons.has(of) : of.some((code) => down.has(code))));
  const uses = (is) => { if (surface !== is) { surface = is; serial += 1; } };

  const input = {
    state,
    get moved() { return moved; },
    get serial() { return serial; },
    get surface() { return surface; },
    get bound() { return bound; },
    uses,
    bind(inputs, rebound) {
      const held = [...down];
      bound = compile(inputs, { rebound, tell: once });
      input.release();
      const names = new Set(bound.actions.map((action) => action.name));
      for (const kind of ['held', 'pressed', 'released', 'actions']) { for (const name of Object.keys(state[kind])) if (!names.has(name)) delete state[kind][name]; for (const name of names) state[kind][name] ??= false; }
      for (const name of Object.keys(state.axes)) if (!bound.axis.has(name) && !ENGINE.includes(name)) delete state.axes[name];
      for (const name of ENGINE) state.axes[name] ??= 0;
      for (const { name } of bound.axes) state.axes[name] ??= 0;
      state.pressed.pointerLockLost ??= false;
      for (const code of held) down.add(code);
      serial += 1;
    },
    shut(name, isShut) {
      if (shut.has(name) === isShut) return;
      if (isShut) { shut.add(name); const act = acts.get(name); if (act && act.sources.size > 0) { act.sources.clear(); edge(act, false, undefined); } } else shut.delete(name);
      serial += 1;
    },
    isShut: (name) => shut.has(name),
    key(code, isDown, mods = 0) {
      os = mods;
      if (isDown) {
        if (down.has(code)) return bound.byCode.has(code);
        uses('keyboard');
        down.add(code);
        tapped.add(code);
        stirred = true;
      } else { down.delete(code); stirred = true; }
      const mine = bound.byCode.get(code), isOs = /^(Shift|Control|Alt|Meta)/.test(code);
      if (mine !== undefined) for (const action of mine) { if (!isDown) free(action.name, code); else if (allows(action, isOs)) hold(action.name, code); }
      return mine !== undefined || bound.axes.some((axis) => axis.pairs.some((pair) => pair.less.includes(code) || pair.more.includes(code)));
    },
    button(button, isDown, mods = 0) {
      os = mods;
      if (isDown) { buttons.add(button); uses('keyboard'); } else buttons.delete(button);
      stirred = true;
      for (const action of bound.actions) if (action.button === button) { if (!isDown) free(action.name, 'm' + button); else if (allows(action, true)) hold(action.name, 'm' + button); }
    },
    drag(dx, dy) { mouseX += dx; mouseY += dy; if (dx !== 0 || dy !== 0) stirred = true; },
    wheel(dx, dy, at = now()) {
      if (at - wheelAt > WHEEL_REST || (notches !== 0 && Math.sign(-dy) !== Math.sign(notches))) notches = 0;
      const isHard = Math.abs(dy) >= HARD_NOTCH && at - wheelAt > 20;
      wheelAt = at;
      wheelY -= dy / (2 * NOTCH);
      wheelX += dx / (2 * NOTCH);
      stirred = true;
      notches += isHard ? Math.sign(-dy) * Math.max(NOTCH, Math.abs(dy)) : -dy;
      while (Math.abs(notches) >= NOTCH) {
        const way = Math.sign(notches);
        notches -= way * NOTCH;
        for (const action of bound.actions) if (action.notch === way && allows(action, true)) pulse(action.name, 'w');
        if (isHard) { notches = 0; break; }
      }
    },
    pinch(change) { wheelY += change; stirred = true; },
    twist(change) { twist += change; stirred = true; },
    pad(pad) {
      const { axes, buttons: keys } = pad;
      for (let at = 0; at < sticks.length; at += 1) sticks[at] = Math.abs(axes[at] ?? 0) < 0.01 ? 0 : axes[at];
      let used = false;
      for (let at = 0; at < keys.length; at += 1) {
        const isDown = keys[at].pressed || keys[at].value > 0.5;
        if (isDown === padDown.has(at)) continue;
        if (isDown) { padDown.add(at); used = true; } else padDown.delete(at);
        for (const action of bound.actions) if (action.pad === at) { if (isDown) hold(action.name, 'p' + at); else free(action.name, 'p' + at); }
      }
      input.triggers[0] = keys[6]?.value ?? 0;
      input.triggers[1] = keys[7]?.value ?? 0;
      if (used || sticks.some((value, at) => at < 4 && Math.abs(value) > 0.3)) uses('gamepad');
    },
    triggers: new Float64Array(2),
    sticks,
    padGone() { sticks.fill(0); input.triggers.fill(0); for (const at of padDown) for (const action of bound.actions) if (action.pad === at) free(action.name, 'p' + at); padDown.clear(); },
    hold, free, pulse,
    act(name, data, how = {}) {
      name = String(name);
      if (!bound.action.has(name)) { once(`sendAction("${name}"): world.config.yaml has no inputs.actions.${name}`); return; }
      if (how?.down === true) hold(name, 'ui', data);
      else if (how?.down === false) free(name, 'ui', data);
      else pulse(name, 'ui', data ?? {});
    },
    axis(name, value) {
      if (!bound.axis.has(name)) { once(`sendAxis("${name}"): world.config.yaml has no inputs.axes.${name}`); return; }
      sent.set(name, Number(value) || 0);
      stirred = true;
    },
    nudge(name, by) { nudged.set(name, (nudged.get(name) ?? 0) + by); stirred = true; },
    lockLost() { lost = true; stirred = true; },
    layout(map) { layout = map; serial += 1; },
    labelOf: (kind, name) => labelOf(bound, kind, name, surface, layout),
    release() {
      down.clear(); buttons.clear(); padDown.clear(); os = 0;
      for (const act of acts.values()) if (act.sources.size > 0) { act.sources.clear(); edge(act, false, undefined); }
      sent.clear();
    },
    take(engine) {
      for (let at = 0; at < lit.length; at += 2) lit[at][lit[at + 1]] = false;
      lit.length = 0;
      let data = null, live = stirred;
      stirred = false;
      let kept = 0;
      for (const act of busy) {
        const first = act.edges.shift();
        if (first !== undefined) {
          const kind = first.isDown ? 'pressed' : 'released';
          if (act.isHeld !== first.isDown) heldCount += first.isDown ? 1 : -1;
          act.isHeld = first.isDown;
          state.held[act.name] = first.isDown;
          state[kind][act.name] = true;
          lit.push(state[kind], act.name);
          const mode = bound.action.get(act.name)?.mode;
          if (mode === 'hold') state.actions[act.name] = first.isDown;
          else if ((mode === 'keyup') !== first.isDown) { state.actions[act.name] = true; lit.push(state.actions, act.name); }
          if (first.isDown) state.pressedAt[act.name] = first.at;
          if (first.data !== undefined) (data ??= {})[act.name] = first.data;
        }
        if (act.edges.length > 0) { busy[kept] = act; kept += 1; stirred = true; }
      }
      busy.length = kept;
      state.actionData = data ?? NOTHING;
      if (lost) { state.pressed.pointerLockLost = true; lit.push(state.pressed, 'pointerLockLost'); lost = false; }
      const { axes } = state;
      Object.assign(axes, engine);
      axes.touchTwist = twist;
      for (const axis of bound.axes) {
        if (axis.isLook) continue;
        let value = 0;
        for (const pair of axis.pairs) {
          let part = 0;
          for (const code of pair.more) if (down.has(code) || tapped.has(code)) { part += 1; break; }
          for (const code of pair.less) if (down.has(code) || tapped.has(code)) { part -= 1; break; }
          value += part;
        }
        value = clamp(value);
        if (axis.pad !== null) value = clamp(value + (axis.pad.trigger !== undefined ? input.triggers[axis.pad.trigger - 6] : axis.pad.sign * curved(sticks[axis.pad.stick], axis.rest)));
        if (axis.mouse === 'deltaX') value += mouseX; else if (axis.mouse === 'deltaY') value += mouseY; else if (axis.mouse === 'wheelY') value += wheelY; else if (axis.mouse === 'wheelX') value += wheelX;
        const own = sent.get(axis.name);
        if (own !== undefined) value += own;
        if (nudged.size > 0) value += nudged.get(axis.name) ?? 0;
        axes[axis.name] = value;
        if (value !== 0) live = true;
      }
      tapped.clear();
      nudged.clear();
      mouseX = mouseY = wheelX = wheelY = twist = 0;
      moved = live || axes.lookX !== 0 || axes.lookY !== 0 || heldCount > 0;
      return state;
    },
  };
  input.mods = (event) => (event.shiftKey ? OS_BITS.shift : 0) | (event.ctrlKey ? OS_BITS.ctrl : 0) | (event.altKey ? OS_BITS.alt : 0) | (event.metaKey ? OS_BITS.meta : 0);
  return input;
}
