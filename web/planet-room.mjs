import { knownHost, rememberHost } from './shell/host-key.mjs';
import { steady } from './shell/steady-clock.mjs';

const TOOLS = [
  { name: 'Dig', key: '1', hint: 'Digs the sand you look at. Hold Shift to heap it up.' },
  { name: 'Chop', key: '2', hint: 'Strikes the tree or rock you look at.' },
  { name: 'Light', key: '3', hint: 'Sets fire to the wood you look at.' },
  { name: 'Douse', key: '4', hint: 'Puts out the fire you look at.' },
];
const LOOK_PER_PIXEL = 0.0022;
const TOUCH_LOOK_PER_PIXEL = 0.0052;
const STICK_PIXELS = 52;
const TAP_MS = 220;
const TAP_PIXELS = 12;
const STICK_SHARE = 0.42;
const DATA = 0;
const OPENED = 1;
const CLOSED = 2;
const HOST = 3;
const HIDDEN_BEAT_MS = 40;
const FROZEN_MS = 3000;
const STATUS_MS = 250;
const SAY_MS = 5000;
const GREETING_MS = 8000;
const WHEEL_MS = 120;
const GAME_KEYS = new Set(['KeyW', 'KeyA', 'KeyS', 'KeyD', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Space', 'ShiftLeft', 'ShiftRight', 'KeyE', 'KeyF']);

const STYLE = `
#living { position: absolute; inset: 0; pointer-events: none; font: 13px/1.35 system-ui, sans-serif; color: #fff7e6; user-select: none; -webkit-user-select: none; }
#living .aim { position: absolute; left: 50%; top: 50%; width: 5px; height: 5px; margin: -2.5px 0 0 -2.5px; border-radius: 50%; background: #fffc; box-shadow: 0 0 0 1px #0006; }
#living .note { position: absolute; right: 12px; top: 10px; padding: 3px 9px; border-radius: 9px; background: #0009; font-variant-numeric: tabular-nums; }
#living .note:empty, #living .hint:empty { display: none; }
#living .hint { position: absolute; left: 50%; bottom: 68px; transform: translateX(-50%); padding: 4px 11px; border-radius: 9px; background: #0009; max-width: 84%; text-align: center; transition: opacity .5s; }
#living .hint.gone { opacity: 0; }
#living .tools { position: absolute; left: 50%; bottom: 14px; transform: translateX(-50%); display: flex; gap: 6px; pointer-events: auto; }
#living button { min-width: 58px; min-height: 44px; border: 1px solid #fff5; border-radius: 10px; background: #0009; color: inherit; font: inherit; cursor: pointer; touch-action: none; }
#living button[aria-pressed="true"] { background: #f2c063; border-color: #f2c063; color: #1d1304; }
#living button:focus-visible { outline: 2px solid #fff; outline-offset: 2px; }
#living .ask { position: absolute; left: 50%; top: 18%; transform: translateX(-50%); display: grid; gap: 10px; justify-items: center; padding: 14px 18px; border-radius: 12px; background: #000c; max-width: 84%; text-align: center; pointer-events: auto; }
#living .ask[hidden] { display: none; }
#living .ask button { padding: 0 16px; }
#living .touch { position: absolute; right: 16px; bottom: 76px; display: none; flex-direction: column; gap: 10px; pointer-events: auto; }
#living.touched .touch { display: flex; }
#living.touched .touch button { min-width: 68px; min-height: 58px; }
#living .stick { position: absolute; width: 104px; height: 104px; margin: -52px 0 0 -52px; border: 2px solid #fff6; border-radius: 50%; display: none; }
#living .stick i { position: absolute; left: 50%; top: 50%; width: 44px; height: 44px; margin: -22px 0 0 -22px; border-radius: 50%; background: #fff7; }
`;

const element = (parent, tag, className, text) => {
  const made = parent.appendChild(document.createElement(tag));
  if (className) made.className = className;
  if (text) made.textContent = text;
  return made;
};

function createControls(stage, canvas) {
  element(document.head, 'style', '', STYLE);
  const panel = element(stage, 'div');
  panel.id = 'living';
  element(panel, 'div', 'aim');
  const note = element(panel, 'div', 'note');
  const hint = element(panel, 'div', 'hint', 'Click to look around. W A S D walks, Space jumps, the mouse button or E uses the tool.');
  hint.setAttribute('role', 'status');
  const stick = element(panel, 'div', 'stick');
  const knob = element(stick, 'i');
  const held = new Set();
  const state = { tool: 0, look: [0, 0], stick: [0, 0], press: false, tapped: false, jump: false, jumped: false };
  let hintTimer = 0;
  let isGreeting = true;
  let hasBegun = false;
  const fadeAfter = (ms) => {
    clearTimeout(hintTimer);
    hintTimer = setTimeout(() => hint.classList.add('gone'), ms);
  };
  const say = (text) => {
    isGreeting = false;
    hint.textContent = text;
    hint.classList.remove('gone');
    fadeAfter(SAY_MS);
  };
  const begin = () => {
    if (hasBegun) return;
    hasBegun = true;
    if (isGreeting) fadeAfter(GREETING_MS);
  };
  const noticeInput = (taken) => {
    if (!hasBegun || !isGreeting || !taken.some(Boolean)) return;
    isGreeting = false;
    fadeAfter(0);
  };

  const tools = element(panel, 'div', 'tools');
  const buttons = TOOLS.map(({ name, key }, index) => {
    const button = element(tools, 'button', '', name);
    button.type = 'button';
    button.title = name + ' (' + key + ')';
    button.addEventListener('click', () => choose(index));
    return button;
  });
  const choose = (index) => {
    state.tool = index;
    say(TOOLS[index].hint);
  };
  const hold = (index) => buttons.forEach((button, at) => button.setAttribute('aria-pressed', String(at === index)));
  hold(0);

  const ask = element(panel, 'div', 'ask');
  ask.setAttribute('role', 'alert');
  ask.hidden = true;
  const question = element(ask, 'span');
  const answer = element(ask, 'button');
  answer.type = 'button';
  let accept = () => {};
  answer.addEventListener('click', () => accept());

  const pad = element(panel, 'div', 'touch');
  const holdButton = (label, down, up) => {
    const button = element(pad, 'button', '', label);
    button.type = 'button';
    button.addEventListener('pointerdown', (event) => { event.preventDefault(); button.setPointerCapture(event.pointerId); down(); });
    for (const name of ['pointerup', 'pointercancel']) button.addEventListener(name, up);
  };
  holdButton('Jump', () => { state.jump = true; state.jumped = true; }, () => { state.jump = false; });
  holdButton('Use', () => { state.press = true; state.tapped = true; }, () => { state.press = false; });

  const release = () => { held.clear(); state.press = false; state.jump = false; };
  addEventListener('blur', release);
  document.addEventListener('visibilitychange', () => { if (document.hidden) release(); });
  addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || /^(INPUT|TEXTAREA|SELECT)$/.test(event.target?.tagName ?? '')) return;
    const tool = TOOLS.findIndex(({ key }) => key === event.key);
    if (tool >= 0) choose(tool);
    if (!GAME_KEYS.has(event.code) || (event.target?.tagName === 'BUTTON' && event.code === 'Space')) return;
    event.preventDefault();
    if (event.repeat) return;
    held.add(event.code);
    if (event.code === 'Space') state.jumped = true;
    if (event.code === 'KeyE' || event.code === 'KeyF') state.tapped = true;
  });
  addEventListener('keyup', (event) => held.delete(event.code));

  const locked = () => document.pointerLockElement === canvas;
  const fingers = new Map();
  const turn = (dx, dy, scale) => { state.look[0] += dx * scale; state.look[1] -= dy * scale; };
  const showStick = (finger) => {
    stick.style.display = finger ? 'block' : 'none';
    if (!finger) { state.stick = [0, 0]; return; }
    const box = panel.getBoundingClientRect();
    stick.style.left = finger.startX - box.left + 'px';
    stick.style.top = finger.startY - box.top + 'px';
    const [dx, dy] = [finger.x - finger.startX, finger.y - finger.startY];
    const reach = Math.min(1, STICK_PIXELS / Math.max(1, Math.hypot(dx, dy)));
    state.stick = [dx * reach / STICK_PIXELS, -dy * reach / STICK_PIXELS];
    knob.style.transform = 'translate(' + dx * reach + 'px,' + dy * reach + 'px)';
  };
  canvas.style.touchAction = 'none';
  canvas.addEventListener('contextmenu', (event) => event.preventDefault());
  let wheeledAt = -Infinity;
  canvas.addEventListener('wheel', (event) => {
    if (event.ctrlKey) return;
    event.preventDefault();
    if (!event.deltaY || event.timeStamp - wheeledAt < WHEEL_MS) return;
    wheeledAt = event.timeStamp;
    choose((state.tool + (event.deltaY > 0 ? 1 : TOOLS.length - 1)) % TOOLS.length);
  }, { passive: false });
  canvas.addEventListener('pointerdown', (event) => {
    if (event.pointerType === 'touch') {
      panel.classList.add('touched');
      const box = canvas.getBoundingClientRect();
      const steers = event.clientX - box.left < box.width * STICK_SHARE && ![...fingers.values()].some((finger) => finger.steers);
      const finger = { steers, startX: event.clientX, startY: event.clientY, x: event.clientX, y: event.clientY, since: event.timeStamp };
      fingers.set(event.pointerId, finger);
      canvas.setPointerCapture(event.pointerId);
      if (steers) showStick(finger);
      return;
    }
    if (event.button !== 0) return;
    if (locked()) {
      state.press = true;
      state.tapped = true;
      return;
    }
    const asked = canvas.requestPointerLock?.();
    asked?.catch?.(() => say('The browser did not hand over the mouse. Drag to look, E uses the tool.'));
  });
  addEventListener('pointermove', (event) => {
    if (event.pointerType !== 'touch') {
      if (locked() || (event.buttons & 3 && event.target === canvas)) turn(event.movementX, event.movementY, LOOK_PER_PIXEL);
      return;
    }
    const finger = fingers.get(event.pointerId);
    if (!finger) return;
    if (!finger.steers) turn(event.clientX - finger.x, event.clientY - finger.y, TOUCH_LOOK_PER_PIXEL);
    finger.x = event.clientX;
    finger.y = event.clientY;
    if (finger.steers) showStick(finger);
  });
  const lift = (event) => {
    if (event.pointerType !== 'touch') { state.press = false; return; }
    const finger = fingers.get(event.pointerId);
    if (!finger) return;
    fingers.delete(event.pointerId);
    if (finger.steers) showStick(null);
    else if (event.type === 'pointerup' && event.timeStamp - finger.since < TAP_MS && Math.hypot(finger.x - finger.startX, finger.y - finger.startY) < TAP_PIXELS) state.tapped = true;
  };
  addEventListener('pointerup', lift);
  addEventListener('pointercancel', lift);

  const either = (...codes) => (codes.some((code) => held.has(code)) ? 1 : 0);
  return {
    say,
    begin,
    hold,
    ask(asked) {
      ask.hidden = !asked;
      if (!asked) return;
      accept = asked.accept;
      if (question.textContent !== asked.question) question.textContent = asked.question;
      if (answer.textContent !== asked.answer) answer.textContent = asked.answer;
    },
    show: (text) => { if (note.textContent !== text) note.textContent = text; },
    take() {
      const right = either('KeyD', 'ArrowRight') - either('KeyA', 'ArrowLeft') + state.stick[0];
      const ahead = either('KeyW', 'ArrowUp') - either('KeyS', 'ArrowDown') + state.stick[1];
      const run = either('ShiftLeft', 'ShiftRight') || Math.hypot(...state.stick) > 0.94 ? 1 : 0;
      const jump = state.jump || state.jumped || held.has('Space') ? 1 : 0;
      const use = state.press || state.tapped || held.has('KeyE') || held.has('KeyF') ? 1 : 0;
      const taken = [right, ahead, state.look[0], state.look[1], run, jump, use, state.tool, either('ShiftLeft', 'ShiftRight'), document.hidden ? 1 : 0];
      noticeInput(taken.slice(0, 7));
      state.look = [0, 0];
      state.jumped = false;
      state.tapped = false;
      return taken;
    },
  };
}

const nostrBundle = () => new Promise((resolve, reject) => {
  if (window.NostrTools) { resolve(); return; }
  const script = document.createElement('script');
  script.src = new URL('./vendor/nostr-tools/nostr.bundle.js', import.meta.url);
  script.onload = () => resolve();
  script.onerror = () => reject(new Error('nostr-tools did not load'));
  document.head.appendChild(script);
});

function beatWhileHidden() {
  const ask = window.requestAnimationFrame.bind(window);
  const cancel = window.cancelAnimationFrame.bind(window);
  const waiting = new Map();
  window.requestAnimationFrame = (callback) => {
    const id = ask((now) => {
      waiting.delete(id);
      callback(now);
    });
    waiting.set(id, callback);
    return id;
  };
  window.cancelAnimationFrame = (id) => {
    waiting.delete(id);
    cancel(id);
  };
  const beat = () => {
    if (!document.hidden) return;
    const due = [...waiting];
    waiting.clear();
    for (const [id, callback] of due) {
      cancel(id);
      try {
        callback(performance.now());
      } catch (error) {
        reportError(error);
      }
    }
  };
  let stop = null;
  const follow = () => {
    if (document.hidden && !stop) stop = steady(beat, HIDDEN_BEAT_MS);
    if (!document.hidden && stop) {
      stop();
      stop = null;
    }
  };
  document.addEventListener('visibilitychange', follow);
  follow();
}

async function openLink({ room, relay, name, hosts }) {
  await nostrBundle();
  const { WireweaveTransport } = await import('./shell/net.mjs');
  const transport = new WireweaveTransport({ relay, room, namespace: 'bevy-planet', displayName: name });
  const roomKey = 'bevy-planet:' + room;
  const picked = [];
  const known = hosts ? null : knownHost(roomKey);
  let remembered = known;
  if (known) picked.push([HOST, transport.idFor(known)]);
  await transport.connect();
  addEventListener('pagehide', (event) => { if (!event.persisted) transport.leave(); });
  return {
    pick: (peer) => picked.push([HOST, peer]),
    remember(peer) {
      const key = transport.keyFor(peer);
      if (!key || key === remembered) return;
      remembered = key;
      rememberHost(roomKey, key);
    },
    drain() {
      const taken = picked.splice(0);
      taken.push(...transport.takeChanges().map(([peer, open]) => [open ? OPENED : CLOSED, peer]));
      for (const [peer, bytes] of transport.drain()) taken.push([DATA, peer, bytes]);
      return taken;
    },
    send: (peer, bytes, reliable) => Boolean(reliable ? transport.sendTo(peer, bytes) : transport.sendUnreliable(peer, bytes)),
  };
}

function statusText({ room, link, failure }) {
  const world = window.__planetLiving;
  if (failure) return failure;
  if (!world) return room ? 'Waiting for the world' : '';
  if (!room) return '';
  if (!link) return 'Connecting to ' + room;
  if (world.role === 'guest' && !world.joined) return (world.host ? 'Waiting for the host of ' : 'Looking for the host of ') + room;
  if (world.role === 'guest' && !world.hostHere) return room + ': the host is away';
  const others = world.players.length;
  const people = others === 0 ? 'nobody else here' : others === 1 ? '1 other here' : others + ' others here';
  return room + ': ' + people + (world.role === 'guest' ? ', ' + Math.round(world.lagMs) + ' ms behind' : '');
}

function hostQuestion({ room, link }) {
  const world = window.__planetLiving;
  if (!link || world?.role !== 'guest' || !world.host || world.hostHere || !world.rivalHost) return null;
  return {
    question: 'The host you know in ' + room + ' is away. Someone else is hosting a room with this name, with a different world.',
    answer: 'Join the other host',
    accept: () => link.pick(world.rivalHost),
  };
}

function hostNotice(told) {
  const world = window.__planetLiving;
  const rival = world?.rivalHost ?? 0;
  if (rival === told.rival) return '';
  told.rival = rival;
  if (!rival) return '';
  if (world.role === 'host') return 'Another page is hosting this room too. Guests stay with the host they met first.';
  return world.hostHere ? 'Someone else also claims to host this room. You stay with your host.' : '';
}

export function openPlanetRoom({ query, stage, canvas }) {
  const controls = createControls(stage, canvas);
  const room = query.get('room');
  const session = { room, link: null, failure: '' };
  const told = { rival: 0 };
  let drainedAt = performance.now();
  if (room) {
    beatWhileHidden();
    document.addEventListener('visibilitychange', () => {
      const frozen = performance.now() - drainedAt > FROZEN_MS;
      if (!document.hidden && frozen && window.__planetLiving?.role === 'host') controls.say('The browser froze this tab while it was hidden, so the room stood still for everyone. Keep the host tab visible.');
    });
    openLink({ room, hosts: query.get('role') === 'host', relay: query.get('relay') || undefined, name: query.get('name') || 'walker' }).then(
      (link) => { session.link = link; },
      (error) => {
        session.failure = 'Offline: ' + error.message;
        console.error('[planet-room] ' + error.message);
      },
    );
  }
  setInterval(() => {
    controls.show(statusText(session));
    controls.ask(hostQuestion(session));
    const notice = hostNotice(told);
    if (notice) controls.say(notice);
    const world = window.__planetLiving;
    if (world?.ready) controls.begin();
    if (world?.role === 'guest' && world.host) session.link?.remember(world.host);
  }, STATUS_MS);
  window.__planetRoom = {
    takeInput: () => controls.take(),
    say: (text) => controls.say(text),
    hold: (tool) => controls.hold(tool),
    drain: () => {
      drainedAt = performance.now();
      return session.link?.drain() ?? [];
    },
    send: (peer, bytes, reliable) => session.link?.send(peer, bytes, reliable) ?? false,
  };
}
