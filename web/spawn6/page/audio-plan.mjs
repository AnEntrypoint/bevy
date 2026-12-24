export const BUSES = ['Music', 'SFX', 'UI', 'Ambience', 'Voice', 'Footsteps'];
const base = (ref) => String(ref).split(/[?#]/)[0].split('/').pop().toLowerCase();
export function busOf(clip, said) {
  if (said) return said;
  const name = base(clip);
  return name.startsWith('music-') ? 'Music' : name.startsWith('ambience') || /(^|-)bed(-|\.)/.test(name) ? 'Ambience' : name.startsWith('voice-') ? 'Voice' : 'SFX';
}
export const REACH = 40, nearOf = (said, far = REACH) => said ?? Math.min(far / 2, Math.max(4, far / 6));
export function loudAt(distance, said, far = REACH, rolloff = 1) {
  const near = nearOf(said, far);
  if (distance <= near) return 1;
  if (distance >= far) return rolloff >= 1 ? 0 : 1 - rolloff;
  return 1 - (Math.min(1, rolloff) * (distance - near)) / (far - near);
}
export const brightAt = (distance, far = REACH) => 20000 * Math.pow(0.18, Math.min(1, distance / Math.max(1, far)));

export function headOf({ time, timeAt, paused, pitch }, now) {
  if (time === undefined && timeAt === undefined) return null;
  const from = Number(time) || 0;
  return paused || timeAt === undefined ? from : from + ((pitch ?? 1) * Math.max(0, now - timeAt)) / 1000;
}
export function cutOf({ loop, loopStart, loopEnd, end }, length) {
  const last = Math.min(length, end ?? length), start = Math.max(0, Math.min(loopStart ?? 0, last)), stop = Math.max(start, Math.min(loopEnd ?? last, length));
  return { last, start: loop ? start : 0, stop: loop && stop - start > 0.001 ? stop : last };
}
export function placeIn(head, { loop }, { start, stop, last }) {
  if (!loop) return head >= last ? null : Math.max(0, head);
  if (head < stop) return Math.max(0, head);
  return start + ((head - start) % (stop - start));
}

export function musicPlan(music, own = {}) {
  const layers = {};
  for (const [name, layer] of Object.entries(music?.layers ?? {})) if (layer?.ref) layers[name] = { ...layer, bus: 'Music' };
  if (own.music) { delete layers.main; layers['@music'] = { ...(typeof own.music === 'object' ? { ref: own.music.clip, ...own.music } : { ref: own.music }), loop: true, bus: 'Music' }; }
  if (own.ambience) layers['@ambience'] = { ...(typeof own.ambience === 'object' ? { ref: own.ambience.clip, ...own.ambience } : { ref: own.ambience }), loop: true, bus: 'Ambience' };
  return layers;
}

export function choose(voices, most) {
  if (voices.length <= most) return voices.length;
  voices.sort((a, b) => (b.priority ?? 0) - (a.priority ?? 0) || b.loud - a.loud || a.born - b.born);
  return most;
}

export function pathThrough(door, ear, from) { return Math.hypot(from[0] - door.exit[0], from[1] - door.exit[1], from[2] - door.exit[2]) + Math.hypot(door.at[0] - ear[0], door.at[1] - ear[1], door.at[2] - ear[2]); }
export function bend(door, ear, out) {
  const whole = pathThrough(door, ear, out), x = door.at[0] - ear[0], y = door.at[1] - ear[1], z = door.at[2] - ear[2], near = Math.hypot(x, y, z);
  if (near < 1e-6) { out[0] = ear[0]; out[1] = ear[1]; out[2] = ear[2] - whole; return; }
  out[0] = ear[0] + (x / near) * whole; out[1] = ear[1] + (y / near) * whole; out[2] = ear[2] + (z / near) * whole;
}
