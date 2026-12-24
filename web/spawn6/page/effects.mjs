const EASE = 'cubic-bezier(.2,.7,.3,1)';
const share = (value, other) => Math.max(0, Math.min(1, Number(value ?? other) || 0));
export function rumbleOf({ kind, duration = 200, startDelay = 0, strongMagnitude, weakMagnitude, leftTrigger, rightTrigger }) {
  const asks = [startDelay, strongMagnitude, weakMagnitude, leftTrigger, rightTrigger].some((value) => value !== undefined && value !== 0);
  if (kind !== 'dual-rumble' && kind !== 'trigger-rumble' && !asks) return null;
  const isTriggers = kind === 'trigger-rumble' || leftTrigger !== undefined || rightTrigger !== undefined, force = isTriggers ? 0 : 1;
  const effect = { startDelay: Math.max(0, Math.min(5000, Number(startDelay) || 0)), duration: Math.max(0, Math.min(5000, Number(duration) || 0)), strongMagnitude: share(strongMagnitude, force), weakMagnitude: share(weakMagnitude, force) };
  if (isTriggers) { effect.leftTrigger = share(leftTrigger, 0); effect.rightTrigger = share(rightTrigger, 0); }
  return { type: isTriggers ? 'trigger-rumble' : 'dual-rumble', effect };
}
export function makeRumble(padInUse, wanted, buzz) {
  return (said) => {
    const its = rumbleOf(said);
    if (its === null) { if (said.duration !== undefined) buzz(Number(said.duration)); else buzz(said.kind); return; }
    if (!wanted()) return;
    const actuator = padInUse()?.vibrationActuator, { type, effect } = its;
    if (!actuator?.playEffect) { if (navigator.vibrate && navigator.userActivation?.hasBeenActive !== false) navigator.vibrate(effect.startDelay > 0 ? [0, effect.startDelay, effect.duration] : effect.duration); return; }
    actuator.playEffect(type, effect).catch(() => { if (type === 'trigger-rumble') { const force = Math.max(effect.leftTrigger, effect.rightTrigger); actuator.playEffect('dual-rumble', { startDelay: effect.startDelay, duration: effect.duration, strongMagnitude: Math.max(effect.strongMagnitude, force), weakMagnitude: Math.max(effect.weakMagnitude, force) }).catch(() => {}); } });
  };
}
export function makeEffects({ own, haptic }) {
  const layer = document.createElement('div'), parts = {};
  layer.id = 'spawn6-effects';
  const part = (name) => { if (parts[name] === undefined) { parts[name] = document.createElement('div'); parts[name].dataset.effect = name; layer.append(parts[name]); } return parts[name]; };
  let flashed = -1e9, letter = 0, edge = '';
  const seconds = (value, other) => Math.max(0.02, Math.min(10, Number(value) || other)) * 1000;
  return {
    layer,
    event({ name, payload = {} }) {
      if (name === 'screenFlash') {
        const now = performance.now();
        if (own.reduceFlashing || now - flashed < 333) return true;
        flashed = now;
        const el = part('flash');
        el.style.background = payload.color ?? '#fff';
        el.animate([{ opacity: Math.max(0, Math.min(1, payload.intensity ?? 0.35)) }, { opacity: 0 }], { duration: seconds(payload.duration, 0.15), easing: 'ease-out' });
        return true;
      }
      if (name === 'outlinePage') {
        const el = part('outline'), pulses = own.reduceFlashing ? 1 : Math.max(1, Math.min(6, payload.pulses ?? 1));
        el.style.boxShadow = `inset 0 0 0 ${Math.max(1, payload.width ?? 3)}px ${payload.color ?? '#fff'}`;
        el.animate([{ opacity: 0 }, { opacity: 1, offset: 0.2 }, { opacity: 0 }], { duration: seconds(payload.duration, 0.45), iterations: pulses });
        return true;
      }
      if ((name === 'screenShake' || name === 'hitstop') && payload.haptic !== false) haptic({ kind: 'dual-rumble', duration: Math.min(1, Number(payload.duration) || (name === 'hitstop' ? 0.05 : 0.2)) * 1000, strongMagnitude: name === 'hitstop' ? 0.6 : payload.intensity ?? 0.3, weakMagnitude: name === 'hitstop' ? 0.6 : payload.intensity ?? 0.3 });
      if (name === 'haptic') { haptic(payload); return true; }
      return false;
    },
    letterbox(to) {
      const next = Math.max(0, Math.min(1, Number(to) || 0));
      if (next === letter) return;
      letter = next;
      for (const side of ['top', 'bottom']) { const el = part('bar-' + side); el.style.transition = own.reduceMotion ? 'none' : `height .4s ${EASE}`; el.style.height = next * 12 + 'vh'; }
    },
    vignette(to) {
      const size = Math.max(0, Math.min(1, Number(to?.intensity ?? to) || 0)), next = size === 0 ? '' : `radial-gradient(ellipse at center, transparent ${Math.round(70 - size * 45)}%, ${to?.color ?? '#000'} 130%)`;
      if (next === edge) return;
      edge = next;
      const el = part('vignette');
      el.style.background = next;
      el.style.opacity = size === 0 ? 0 : 0.35 + size * 0.65;
    },
  };
}
