() => {
  const f = window.__terrain && window.__terrain.frame;
  const sp = window.__spoint && window.__spoint.where ? window.__spoint.where() : null;
  if (!f || !sp) return null;
  const w = sp.position;
  const l = [w[0] - 0.35, w[1] + 1.1, w[2] - 4.0];
  const P = f.localToWorld(l[0], l[1], l[2]);
  const Pz = f.localToWorld(l[0], l[1], l[2] + 1);
  const d = [Pz[0] - P[0], Pz[1] - P[1], Pz[2] - P[2]];
  const n = Math.hypot(d[0], d[1], d[2]);
  const up = f.localToDir(l[0], l[2], l[1]);
  const radial = Math.hypot(P[0], P[1], P[2]);
  return { position: P, forward: d.map(v => v / n), up, radial, player: w, local: l, fov: window.__camera ? window.__camera.fov : null };
}