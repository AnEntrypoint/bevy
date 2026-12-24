export const createPhysics = () => ({ async ready() {} });

export function createRooms(kit) {
  let isIn = false, made = 0;
  return {
    clientId: 'here', userId: 'here', slot: 0, isHost: true, id: 'alone', latencyMs: 0, now: () => Date.now(), newId: () => 'here-' + (made += 1).toString(36), runs: () => true, runsProgram: () => true, simulatedBy: () => 'server',
    async ready() {}, event() {}, claim() {}, sent() {}, hidden() {}, leave() {}, invite: () => null, menu: () => [], people: () => ['here'],
    frame() { if (isIn) return; isIn = true; kit.world.join({ clientId: 'here', userId: 'here', displayName: 'Tester', isGuest: true, isLocal: true, state: null }); },
  };
}

export function createDraw(kit) {
  const at = new Float64Array(7), out = new Float64Array(3), heights = new Map();
  let pen = null, ground = null;
  function project(x, y, z, into) {
    const { position: p, quaternion: q, fov } = kit.world.view, dx = x - p[0], dy = y - p[1], dz = z - p[2], [a, b, c, w] = q;
    const tx = 2 * (c * dy - b * dz), ty = 2 * (a * dz - c * dx), tz = 2 * (b * dx - a * dy);
    const cx = dx + w * tx + (c * ty - b * tz), cy = dy + w * ty + (a * tz - c * tx), cz = dz + w * tz + (b * tx - a * ty);
    if (cz > -0.05) return false;
    const focal = innerHeight / 2 / Math.tan((fov * Math.PI) / 360);
    into[0] = innerWidth / 2 + (cx / -cz) * focal; into[1] = innerHeight / 2 - (cy / -cz) * focal; into[2] = -cz;
    return true;
  }
  const highAt = (x, z) => { const key = x + ' ' + z; let y = heights.get(key); if (y === undefined) heights.set(key, (y = ground.heightAt(x, z))); return y; };
  return {
    progress: { done: 1, of: 1 }, async ready() { pen = kit.canvas.getContext('2d'); }, resize() {}, project, stats: () => ({ fps: 60, drawCalls: 0, triangles: 0, instances: 0, gpuMs: 0 }), ray: () => false, pick: () => null, bounds: () => null, onModel: () => () => {},
    async picture() { return createImageBitmap(kit.canvas); }, async image() { return 'data:,'; },
    frame() {
      const { canvas, world } = kit, me = world.localPlayer();
      if (canvas.width !== innerWidth || canvas.height !== innerHeight) { canvas.width = innerWidth; canvas.height = innerHeight; }
      pen.fillStyle = '#9db8cf';
      pen.fillRect(0, 0, canvas.width, canvas.height);
      if (me === null) return;
      if (ground?.of !== me.place) { ground = world.ground(me.place); heights.clear(); ground.of = me.place; }
      const { position: p } = world.view, bx = Math.round(p[0] / 2) * 2, bz = Math.round(p[2] / 2) * 2;
      pen.fillStyle = '#43553f';
      for (let i = -20; i <= 20; i += 1) for (let j = -20; j <= 20; j += 1) { const x = bx + i * 2, z = bz + j * 2; if (project(x, highAt(x, z), z, out)) pen.fillRect(out[0] - 1.5, out[1] - 1.5, 3, 3); }
      pen.font = '10px monospace';
      for (const row of world.rows(me.place)) {
        if (row === me || row.kind === 'camera') continue;
        world.poseOf(row, at, true);
        if (!project(at[0], at[1], at[2], out) || out[2] > 120) continue;
        const size = Math.max(3, 300 / out[2]);
        pen.fillStyle = row.data.visible === false ? '#8886' : '#b3472f';
        pen.fillRect(out[0] - size / 2, out[1] - size, size, size);
        pen.fillStyle = '#000';
        if (out[2] < 40) pen.fillText(row.id, out[0], out[1]);
      }
    },
  };
}
