const EASE = 'cubic-bezier(.2,.7,.3,1)';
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
      if (name === 'haptic') { const { kind, duration, strongMagnitude, weakMagnitude } = payload; if (duration !== undefined) haptic(Number(duration), strongMagnitude, weakMagnitude); else haptic(kind); return true; }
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
