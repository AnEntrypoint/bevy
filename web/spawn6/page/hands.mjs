import { makeGestures } from './touch-plan.mjs';
import { lockOf } from './look.mjs';

const TYPES = 'input,textarea,select,[contenteditable=""],[contenteditable="true"]';
const isDriven = () => navigator.webdriver === true;

export function makeHands({ canvas, input, look, touch, inShell, shellOpen, camera, is2d, pick, onPress, pinches, looks, gestureOf, onTap = () => {} }) {
  let isLocked = false, wantsLock = false, isLeaving = false, dragging = -1, modal = false, swallowed = -1, raw = false, pressAt = null, hasPressed = false, onUi = false;
  const fingers = new Map(), { pointer } = input.state;
  let apart = 0, turned = 0;
  const windows = new Map();

  const mode = () => lockOf(camera()?.pointerLock, is2d());
  const isWorld = (event) => { const at = event.target; if (at === canvas) return true; const root = at?.ownerDocument?.documentElement; return at === root || at === at?.ownerDocument?.body || at?.id === 'spawn6-hud' || at?.id === 'spawn6-over'; };
  const isTyping = (event) => typeof event.target?.closest === 'function' && event.target.closest(TYPES) !== null;
  function place(x, y) {
    if (pointer.x === x && pointer.y === y) return;
    pointer.x = x;
    pointer.y = y;
    pointer.ndcX = (x / innerWidth) * 2 - 1;
    pointer.ndcY = 1 - (y / innerHeight) * 2;
  }
  async function lock() {
    if (isLocked || isDriven() || !canvas.requestPointerLock) return;
    isLeaving = false;
    const asks = camera()?.pointerLock, unadjusted = raw || asks?.unadjustedMovement === true;
    try { await canvas.requestPointerLock(unadjusted ? { unadjustedMovement: true } : undefined); } catch (error) { if (unadjusted && error?.name === 'NotSupportedError') { try { await canvas.requestPointerLock(); } catch { wantsLock = true; } } else wantsLock = true; }
  }
  function unlock() { if (document.pointerLockElement === null) return; isLeaving = true; document.exitPointerLock(); }
  const gestures = makeGestures((gesture, how) => {
    const action = gestureOf(gesture);
    if (action === undefined) return;
    if (how === 'pulse') input.pulse(action, 'g'); else input[how](action, 'g' + gesture);
  }, (gesture) => gestureOf(gesture) !== undefined);

  const ofWorld = () => [...fingers.values()].filter((finger) => finger.role === 'world');
  function spread() {
    const [a, b] = ofWorld();
    return [Math.hypot(b.x - a.x, b.y - a.y), Math.atan2(b.y - a.y, b.x - a.x)];
  }

  const hears = {
    pointerdown(event) {
      hasPressed = true;
      onPress(event);
      pressAt = inShell(event) || !(isLocked || isWorld(event)) || event.button !== 0 ? null : { id: event.pointerId, x: event.clientX, y: event.clientY, isLocked };
      if (inShell(event) || event.pointerType === 'mouse') return;
      input.uses('touch');
      if (!isWorld(event)) { pointer.overUi = true; return; }
      event.preventDefault();
      pointer.overUi = false;
      const stick = touch.stickAt(event.clientX, event.clientY);
      const isFree = stick !== null && ![...fingers.values()].some((finger) => finger.stick === stick);
      if (isFree) { fingers.set(event.pointerId, { role: 'stick', stick }); stick.down(event.clientX, event.clientY); return; }
      place(event.clientX, event.clientY);
      fingers.set(event.pointerId, { role: 'world', x: event.clientX, y: event.clientY });
      if (ofWorld().length === 2) { gestures.cancel(); [apart, turned] = spread(); return; }
      const tags = input.bound.action.get(gestureOf('press'))?.touch?.tags;
      gestures.down(event.pointerId, event.clientX, event.clientY, performance.now(), tags === undefined || pick(event.clientX, event.clientY, tags));
    },
    pointermove(event) {
      if (event.pointerType === 'mouse') return;
      const finger = fingers.get(event.pointerId);
      if (finger === undefined) return;
      if (finger.role === 'stick') { finger.stick.move(event.clientX, event.clientY); return; }
      const dx = event.clientX - finger.x, dy = event.clientY - finger.y;
      finger.x = event.clientX;
      finger.y = event.clientY;
      const others = ofWorld();
      if (others.length >= 2) {
        const [wide, angle] = spread();
        if (pinches() && apart > 0) input.pinch((wide - apart) / 160);
        let by = angle - turned;
        if (by > Math.PI) by -= 2 * Math.PI; else if (by < -Math.PI) by += 2 * Math.PI;
        input.twist(by);
        [apart, turned] = [wide, angle];
        return;
      }
      place(event.clientX, event.clientY);
      gestures.move(event.pointerId, event.clientX, event.clientY);
      if (looks() && !gestures.holds) look.pixels(dx, dy, true);
    },
    pointerup(event) {
      onPress(event);
      if (pressAt !== null && pressAt.id === event.pointerId) { const its = pressAt; pressAt = null; if (event.type === 'pointerup' && (its.isLocked || Math.hypot(event.clientX - its.x, event.clientY - its.y) < 9)) onTap(its.isLocked ? innerWidth / 2 : its.x, its.isLocked ? innerHeight / 2 : its.y); }
      if (event.pointerType === 'mouse') return;
      const finger = fingers.get(event.pointerId);
      fingers.delete(event.pointerId);
      if (finger?.role === 'stick') finger.stick.up();
      else if (finger?.role === 'world') { if (event.type === 'pointercancel') gestures.cancel(); else gestures.up(event.pointerId, performance.now()); }
    },
    mousedown(event) {
      if (inShell(event) || event.sourceCapabilities?.firesTouchEvents) return;
      const world = isLocked || isWorld(event);
      pointer.overUi = !world;
      if (!world) return;
      event.preventDefault();
      if (!isLocked) {
        window.focus();
        document.activeElement?.blur?.();
        place(event.clientX, event.clientY);
      }
      const how = mode();
      if (how === 'locked' && !isLocked && !modal && !isDriven()) { lock(); if (input.surface !== 'touch') { swallowed = event.button; return; } }
      if (how === 'any' || (how === 'locked' && isDriven()) || how === event.button || (how === 'free' && event.button === 2)) { if (dragging < 0) { dragging = event.button; if (!isDriven() && looks()) lock(); } }
      input.button(event.button, true, input.mods(event));
    },
    mouseup(event) {
      if (event.button === swallowed) { swallowed = -1; return; }
      if (event.button === dragging) { dragging = -1; if (mode() !== 'locked') unlock(); }
      if (input.bound.takesSides && event.button > 2) event.preventDefault();
      input.button(event.button, false, input.mods(event));
    },
    mousemove(event) {
      if (event.sourceCapabilities?.firesTouchEvents) return;
      const { movementX: dx, movementY: dy } = event;
      if (isLocked || dragging >= 0) { look.pixels(dx, dy, dragging >= 0); input.drag(dx, dy); if (dx !== 0 || dy !== 0) input.uses('keyboard'); }
      if (isLocked) return;
      onUi = !isWorld(event) || inShell(event);
      pointer.overUi = onUi;
      place(event.clientX, event.clientY);
      if (!onUi && dragging < 0) input.drag(dx, dy);
    },
    wheel(event) {
      if (inShell(event) || (!isLocked && !isWorld(event))) return;
      event.preventDefault();
      const by = event.deltaMode === 1 ? 33.3 : event.deltaMode === 2 ? innerHeight : 1;
      input.wheel(event.deltaX * by, event.deltaY * by);
    },
    contextmenu(event) { if (!inShell(event) && isWorld(event)) event.preventDefault(); },
    keydown(event) {
      if (shellOpen() || inShell(event) || isTyping(event) || event.isComposing) return;
      hasPressed = true;
      const isMine = input.key(event.code, true, input.mods(event));
      if (isMine && !((event.ctrlKey || event.metaKey) && !/^(Control|Meta)/.test(event.code) && !input.bound.byCode.get(event.code)?.some((action) => action.os & 10))) event.preventDefault();
      onPress(event);
    },
    keyup(event) { input.key(event.code, false, input.mods(event)); },
    click(event) { if (inShell(event)) return; const at = event.target; if (at?.closest?.('button') && !at.closest(TYPES)) at.ownerDocument.activeElement?.blur?.(); },
  };
  hears.pointercancel = hears.pointerup;

  const PASSIVE = new Set(['pointerup', 'pointercancel', 'keyup', 'click']);
  return {
    get locked() { return isLocked; },
    get modal() { return modal; },
    get fingers() { return fingers.size; },
    get pressed() { return hasPressed; },
    attach(window_) {
      if (windows.has(window_)) return;
      windows.set(window_, true);
      for (const [type, hear] of Object.entries(hears)) window_.addEventListener(type, hear, { capture: true, passive: PASSIVE.has(type) });
      for (const type of ['gesturestart', 'gesturechange', 'dragstart']) window_.addEventListener(type, (event) => event.preventDefault(), { capture: true, passive: false });
    },
    detach(window_) {
      if (!windows.delete(window_)) return;
      try { for (const [type, hear] of Object.entries(hears)) window_.removeEventListener(type, hear, { capture: true }); } catch {}
    },
    begin() {
      this.attach(window);
      document.addEventListener('pointerlockchange', () => {
        const now = document.pointerLockElement === canvas;
        if (now === isLocked) return;
        isLocked = now;
        if (!now) { if (!isLeaving && mode() === 'locked') input.lockLost(); if (!isLeaving) wantsLock = false; isLeaving = false; }
      });
      addEventListener('blur', () => { setTimeout(() => { if (!document.hasFocus()) { input.release(); dragging = -1; } }, 0); });
      document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') { input.release(); gestures.cancel(); for (const finger of fingers.values()) finger.stick?.up(); fingers.clear(); } });
    },
    setModal(is) {
      if (modal === is) return;
      modal = is;
      if (is) { wantsLock = isLocked; unlock(); input.release(); } else if (wantsLock) { wantsLock = false; if (mode() === 'locked') lock(); }
    },
    relock() { if (!modal && mode() === 'locked') lock(); },
    rawMouse(is) { raw = is; },
    unlock,
    settle() { if (isLocked && dragging < 0 && mode() !== 'locked') unlock(); },
  };
}
