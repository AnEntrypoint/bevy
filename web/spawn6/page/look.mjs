const PER_PIXEL = 0.0006, DRAGGED = 1.75, STICK_SPEED = 0.9, STICK_REST = 0.12, FULL = Math.PI * 2;

export function lockOf(said, is2d) {
  if (said === undefined || said === null) return is2d ? 'free' : 'locked';
  if (said === false) return 'free';
  if (said === true) return 'locked';
  if (said === 'drag') return 'any';
  if (typeof said === 'object' && said.drag) return { left: 0, middle: 1, right: 2 }[said.drag] ?? 'any';
  return 'locked';
}

export function makeLook(own) {
  const view = { yaw: 0, pitch: 0 }, waits = { x: 0, y: 0 };
  let def = null;
  const speed = () => own.lookSensitivity, up = () => (own.invertY ? -1 : 1);
  const holds = (axis) => { const at = def?.orientation; return at?.source === 'look' && !(at.authoredAxes ?? []).includes(axis); };
  function turn(x, y) {
    waits.x += x;
    waits.y += y;
    const by = def?.sensitivity ?? 3;
    if (holds('yaw')) { view.yaw -= x * by; if (view.yaw > Math.PI) view.yaw -= FULL; else if (view.yaw < -Math.PI) view.yaw += FULL; }
    if (holds('pitch')) view.pitch = Math.min(def.maxPitch ?? 1.4, Math.max(def.minPitch ?? -1.4, view.pitch - y * by));
  }
  return {
    view,
    set camera(to) { def = to; },
    get camera() { return def; },
    get isHeld() { return holds('yaw') || holds('pitch'); },
    pixels(dx, dy, isDrag) { const by = PER_PIXEL * speed() * (isDrag ? DRAGGED : 1); turn(dx * by, dy * by * up()); },
    stick(x, y, seconds) {
      const size = Math.hypot(x, y);
      if (size <= STICK_REST) return;
      const by = (((Math.min(1, size) - STICK_REST) / (1 - STICK_REST)) ** 1.6 / size) * STICK_SPEED * speed() * seconds;
      turn(x * by, y * by * up());
    },
    write(axis, value) {
      if (!Number.isFinite(value)) return;
      view[axis] = axis === 'pitch' && holds('pitch') ? Math.min(def.maxPitch ?? 1.4, Math.max(def.minPitch ?? -1.4, value)) : value;
    },
    take(out) { out.lookX = waits.x; out.lookY = waits.y; waits.x = waits.y = 0; },
  };
}
