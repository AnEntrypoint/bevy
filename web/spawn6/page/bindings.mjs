const NAMED = {
  space: ['Space'], shift: ['ShiftLeft', 'ShiftRight'], ctrl: ['ControlLeft', 'ControlRight'], control: ['ControlLeft', 'ControlRight'], alt: ['AltLeft', 'AltRight'],
  meta: ['MetaLeft', 'MetaRight'], cmd: ['MetaLeft', 'MetaRight'], enter: ['Enter', 'NumpadEnter'], escape: ['Escape'], esc: ['Escape'], backspace: ['Backspace'],
  delete: ['Delete'], insert: ['Insert'], home: ['Home'], end: ['End'], pageup: ['PageUp'], pagedown: ['PageDown'], up: ['ArrowUp'], down: ['ArrowDown'], left: ['ArrowLeft'], right: ['ArrowRight'],
  numlock: ['NumLock'], '`': ['Backquote'], '-': ['Minus'], '=': ['Equal'], '[': ['BracketLeft'], ']': ['BracketRight'], '\\': ['Backslash'], ';': ['Semicolon'], "'": ['Quote'], ',': ['Comma'], '.': ['Period'], '/': ['Slash'],
};
const CODES = [
  ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('').map((c) => 'Key' + c), ...'0123456789'.split('').flatMap((c) => ['Digit' + c, 'Numpad' + c]), ...Array.from({ length: 24 }, (_, i) => 'F' + (i + 1)),
  ...['Add', 'Subtract', 'Multiply', 'Divide', 'Enter', 'Decimal', 'Equal', 'Comma'].map((c) => 'Numpad' + c), ...Object.values(NAMED).flat(),
  'CapsLock', 'ScrollLock', 'Pause', 'PrintScreen', 'ContextMenu', 'IntlBackslash', 'IntlRo', 'IntlYen', 'Lang1', 'Lang2', 'Convert', 'NonConvert', 'KanaMode',
  'MediaPlayPause', 'MediaStop', 'MediaTrackNext', 'MediaTrackPrevious', 'AudioVolumeUp', 'AudioVolumeDown', 'AudioVolumeMute', 'BrowserBack', 'BrowserForward', 'BrowserHome', 'BrowserRefresh', 'BrowserSearch',
];
const byLower = new Map(CODES.map((code) => [code.toLowerCase(), code]));
const MOUSE = { left: 0, middle: 1, right: 2, mouse4: 3, mouse5: 4 };
const PAD = { a: 0, cross: 0, b: 1, circle: 1, x: 2, square: 2, y: 3, triangle: 3, lb: 4, rb: 5, lt: 6, rt: 7, select: 8, back: 8, start: 9, l3: 10, r3: 11, dpadup: 12, dpaddown: 13, dpadleft: 14, dpadright: 15 };
const FREE = [0, 1, 2, 3, 4, 5];
const PAD_WORDS = ['A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'Select', 'Start', 'L3', 'R3', 'D-pad up', 'D-pad down', 'D-pad left', 'D-pad right'];
const MOUSE_WORDS = ['Left click', 'Middle click', 'Right click', 'Mouse 4', 'Mouse 5'];
const KEY_WORDS = { ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', Escape: 'Esc', ShiftLeft: 'Shift', ShiftRight: 'Shift', ControlLeft: 'Ctrl', ControlRight: 'Ctrl', AltLeft: 'Alt', AltRight: 'Alt', MetaLeft: 'Meta', MetaRight: 'Meta', NumpadEnter: 'Enter', PageUp: 'Page up', PageDown: 'Page down', Backquote: '`', Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Comma: ',', Period: '.', Slash: '/' };
const OS = { shift: 1, ctrl: 2, control: 2, alt: 4, meta: 8, cmd: 8 };
export const OS_BITS = { shift: 1, ctrl: 2, alt: 4, meta: 8 };

export function codesOf(name) {
  const said = String(name).trim(), low = said === '' && String(name) !== '' ? 'space' : said.toLowerCase();
  if (low === 'tab') return [];
  if (NAMED[low]) return NAMED[low];
  if (/^[a-z]$/.test(low)) return ['Key' + low.toUpperCase()];
  if (/^[0-9]$/.test(low)) return ['Digit' + low];
  const code = byLower.get(low);
  return code === undefined ? [] : [code];
}

const listOf = (value) => (value === undefined || value === null ? [] : Array.isArray(value) ? value : [value]);

function padOf(said) {
  if (typeof said === 'number') return said;
  const low = String(said).toLowerCase();
  if (low in PAD) return PAD[low];
  const raw = /^gamepad:button(\d+)$/.exec(low);
  if (raw) return Number(raw[1]);
  const named = low.replace(/^gamepad:/, '');
  return named in PAD ? PAD[named] : -1;
}

function padAxisOf(said, isMove) {
  if (said === undefined || said === null || said === false) return null;
  const low = String(said).toLowerCase().replace(/^gamepad:/, '');
  if (low === 'lt' || low === 'rt') return { trigger: low === 'lt' ? 6 : 7 };
  const stick = { leftstickx: 0, leftsticky: 1, rightstickx: 2, rightsticky: 3 }[low], raw = /^axis(\d+)$/.exec(low);
  if (stick === undefined && !raw) return { unknown: true };
  if (raw) return { stick: Number(raw[1]), sign: 1, raw: true };
  return { stick, sign: isMove && stick % 2 === 1 ? -1 : 1 };
}

function pairsOf(said, tell) {
  const text = Array.isArray(said) ? said.join('/') : String(said ?? '');
  if (text === '') return [];
  const parts = text.split('/').map((part) => { const codes = codesOf(part); if (codes.length === 0) tell(part); return codes; });
  if (parts.length === 1) return [{ less: [], more: parts[0] }];
  const pairs = [];
  for (let at = 0; at < parts.length; at += 2) pairs.push({ less: parts[at], more: parts[at + 1] ?? [] });
  return pairs;
}
const holds = (pairs, less, more) => pairs.some((pair) => pair.less.includes(less) && pair.more.includes(more));

export function compile(inputs = {}, { rebound = {}, tell = () => {} } = {}) {
  const axes = [], actions = [], byCode = new Map();
  const saidAxes = Object.entries(inputs?.axes ?? {}), saidActions = Object.entries(inputs?.actions ?? {});
  const sticks = new Set(saidAxes.flatMap(([, axis]) => { const pad = padAxisOf(axis?.gamepad, false); return pad?.stick === undefined || pad.raw ? [] : [pad.stick >> 1]; }));
  for (const [name, said] of saidAxes) {
    const axis = said ?? {}, pairs = pairsOf(axis.keys, (key) => tell(`inputs.axes.${name}: "${key}" is no key`));
    const across = holds(pairs, 'KeyA', 'KeyD'), along = holds(pairs, 'KeyS', 'KeyW');
    const isMove = across || along || name === 'moveX' || name === 'moveZ';
    let pad = padAxisOf(axis.gamepad, isMove);
    if (pad?.unknown) { tell(`inputs.axes.${name}: the pad has no "${axis.gamepad}"`); pad = null; }
    if (pad === null && !sticks.has(0) && (across || along)) pad = { stick: across ? 0 : 1, sign: across ? 1 : -1 };
    axes.push({ name, pairs, mouse: axis.mouse ?? null, pad, rest: axis.deadzone ?? 0.1, isLook: name === 'lookX' || name === 'lookY', across, along });
  }
  const taken = new Set(saidActions.flatMap(([, action]) => (action?.gamepad === undefined || action.gamepad === false ? [] : [padOf(action.gamepad)])));
  const free = FREE.filter((button) => !taken.has(button));
  for (const [name, said] of saidActions) {
    const action = said ?? {}, codes = [];
    for (const key of rebound[name] ?? listOf(action.keys)) {
      const found = codesOf(key);
      if (found.length === 0) tell(`inputs.actions.${name}: "${key}" ${String(key).toLowerCase() === 'tab' ? 'is kept by the browser' : 'is no key'}`);
      codes.push(...found);
    }
    const mouse = action.mouse === undefined || action.mouse === null ? null : String(action.mouse);
    if (mouse !== null && !(mouse in MOUSE) && mouse !== 'wheelUp' && mouse !== 'wheelDown') tell(`inputs.actions.${name}: the mouse has no "${mouse}"`);
    const isBound = codes.length > 0 || mouse !== null || action.touch !== undefined;
    let pad = -1;
    if (action.gamepad !== undefined && action.gamepad !== false) { pad = padOf(action.gamepad); if (pad < 0) tell(`inputs.actions.${name}: the pad has no "${action.gamepad}"`); }
    else if (action.gamepad === undefined && isBound && free.length > 0) pad = free.shift();
    let os = 0;
    const with_ = [];
    for (const word of listOf(action.modifiers)) {
      const low = String(word).toLowerCase();
      if (low in OS) os |= OS[low];
      else if (low in MOUSE) with_.push(['mouse', MOUSE[low]]);
      else { const found = codesOf(word); if (found.length === 0) tell(`inputs.actions.${name}: "${word}" is no key`); else with_.push(['keys', found]); }
    }
    const its = { name, codes, button: mouse in MOUSE ? MOUSE[mouse] : -1, notch: mouse === 'wheelUp' ? 1 : mouse === 'wheelDown' ? -1 : 0, pad, os, with: with_, touch: action.touch ?? null, active: action.active ?? null, mode: action.activeOn ?? 'keydown' };
    actions.push(its);
    for (const code of codes) { if (!byCode.has(code)) byCode.set(code, []); byCode.get(code).push(its); }
  }
  return { axes, actions, byCode, axis: new Map(axes.map((axis) => [axis.name, axis])), action: new Map(actions.map((action) => [action.name, action])), looksWithPad: !sticks.has(1), takesSides: actions.some((action) => action.button > 2), touch: inputs?.touch ?? null };
}

export function keyWord(code, layout) {
  const said = layout?.get(code);
  if (said) return said.length === 1 ? said.toUpperCase() : said;
  if (KEY_WORDS[code]) return KEY_WORDS[code];
  return code.replace(/^(Key|Digit)/, '').replace(/^Numpad/, 'Num ').replace(/([a-z])([A-Z])/g, '$1 $2');
}
const bare = (name) => name.slice(name.indexOf(':') + 1);
export const shout = (name) => bare(name).replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/[-_]/g, ' ').toUpperCase();
const GESTURES = { tap: 'Tap', 'double-tap': 'Double-tap', hold: 'Hold', press: 'Touch' };

export function labelOf(bound, kind, name, surface, layout) {
  if (kind === 'axes') {
    const axis = bound.axis.get(name);
    if (axis === undefined) return null;
    if (surface === 'touch') return name === 'moveX' || name === 'moveZ' || name === 'moveY' ? 'Stick' : axis.mouse?.startsWith('wheel') ? 'Pinch' : axis.isLook ? 'Drag' : null;
    if (surface === 'gamepad' && axis.pad) return axis.pad.trigger !== undefined ? PAD_WORDS[axis.pad.trigger] : axis.pad.raw ? 'Axis ' + axis.pad.stick : axis.pad.stick < 2 ? 'Left stick' : 'Right stick';
    if (axis.pairs.length > 0) return [axis.pairs[0].less[0], axis.pairs[0].more[0]].filter(Boolean).map((code) => keyWord(code, layout)).join('/');
    return axis.mouse === null ? null : axis.mouse.startsWith('wheel') ? 'Wheel' : 'Mouse';
  }
  const action = bound.action.get(name);
  if (action === undefined) return null;
  if (surface === 'touch') {
    if (action.touch?.gesture && action.touch.button !== true) return GESTURES[action.touch.gesture] ?? null;
    return action.codes.length === 0 && action.button < 0 && action.touch === null ? null : action.touch?.label ?? shout(name);
  }
  if (surface === 'gamepad' && action.pad >= 0) return PAD_WORDS[action.pad] ?? 'Button ' + action.pad;
  const with_ = [...['Shift', 'Ctrl', 'Alt', 'Meta'].filter((_, bit) => action.os & (1 << bit)), ...action.with.map(([is, of]) => (is === 'mouse' ? MOUSE_WORDS[of] : keyWord(of[0], layout)))];
  const last = action.codes.length > 0 ? keyWord(action.codes[0], layout) : action.button >= 0 ? MOUSE_WORDS[action.button] : action.notch > 0 ? 'Wheel up' : action.notch < 0 ? 'Wheel down' : null;
  return last === null ? null : [...with_, last].join(' + ');
}
