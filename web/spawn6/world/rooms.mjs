const LIGHTS = 256, THIN = 0.1;

export function roomsOf(def) {
  const rows = def.layout.replace(/\r/g, "").replace(/^\n+|\s+$/g, "").split("\n"), wide = Math.max(...rows.map((r) => r.length)), long = rows.length, s = def.tileSize, thick = def.wallThickness ?? s * 0.2, out = [];
  const o = def.origin, centred = o === undefined || o === "center", ox = centred ? (-wide * s) / 2 : o.x ?? o[0], oy = centred ? 0 : o.y ?? o[1] ?? 0, oz = centred ? (-long * s) / 2 : o.z ?? o[2];
  const cells = Array.from({ length: wide * long }, (_, i) => {
    const sign = rows[Math.floor(i / wide)][i % wide] ?? " ", entry = def.legend[sign];
    if (entry === undefined && sign !== " ") throw new Error(`the layout's ${JSON.stringify(sign)} is not in the legend`);
    return entry === undefined || entry === "void" ? null : entry;
  });
  const at = (x, z) => (x < 0 || z < 0 || x >= wide || z >= long ? null : cells[z * wide + x]);
  const look = (its, first) => (its === undefined ? first : typeof its === "string" ? { texture: its } : { ...(its.albedo === undefined ? {} : { texture: its.albedo }), ...(its.color === undefined ? {} : { color: its.color }), ...its.material });
  const box = (kind, x, y, z, w, h, d, material) => out.push({ id: `rooms/${kind}-${out.length}`, feetPosition: { x: ox + x, y: oy + y, z: oz + z }, primitive: { kind: "box", width: w, height: h, depth: d }, material: { wrap: "repeat", ...material }, physics: "static", tags: ["terrain", kind] });
  const sheets = (kind, y, h, lookOf) => {
    const left = cells.map((c) => c !== null);
    for (let z = 0; z < long; z++) for (let x = 0; x < wide; x++) {
      if (!left[z * wide + x]) continue;
      const own = cells[z * wide + x];
      let w = 1, d = 1;
      while (x + w < wide && left[z * wide + x + w] && at(x + w, z) === own) w++;
      grow: for (; z + d < long; d++) for (let k = 0; k < w; k++) if (!left[(z + d) * wide + x + k] || at(x + k, z + d) !== own) break grow;
      for (let b = 0; b < d; b++) left.fill(false, (z + b) * wide + x, (z + b) * wide + x + w);
      box(kind, (x + w / 2) * s, y, (z + d / 2) * s, w * s, h, d * s, lookOf(own));
    }
  };
  sheets("floor", -THIN, THIN, (its) => look(its.floor ?? its.albedo, { color: "oklch(0.55 0.02 80)" }));
  const roof = def.ceiling, high = roof?.height ?? def.wallHeight;
  if (roof?.enabled) sheets("ceiling", high, THIN, () => look(roof.albedo));
  const wall = (x, z, run, isAlong, side, its) => {
    const trim = its.trim ?? its.wall?.trim, long2 = run * s + thick * 2, material = look(its.wall, { color: "oklch(0.75 0.02 80)" });
    const px = isAlong ? (x + run / 2) * s : (x + (side > 0 ? 1 : 0)) * s + (side * thick) / 2, pz = isAlong ? (z + (side > 0 ? 1 : 0)) * s + (side * thick) / 2 : (z + run / 2) * s;
    box("wall", px, 0, pz, isAlong ? long2 : thick, high, isAlong ? thick : long2, material);
    for (const [edge, y] of [[trim, 0], [roof?.enabled ? roof.trim : undefined, high - (roof?.trim?.height ?? 0)]]) {
      if (!edge) continue;
      const off = side * -(thick + edge.depth) / 2;
      box("trim", isAlong ? px : px + off, y, isAlong ? pz + off : pz, isAlong ? run * s : edge.depth, edge.height, isAlong ? edge.depth : run * s, look(edge.albedo));
    }
  };
  for (const side of [-1, 1]) {
    for (let z = 0; z < long; z++) for (let x = 0; x < wide; x++) {
      const own = at(x, z);
      if (own === null || at(x, z + side) !== null || (at(x - 1, z) === own && at(x - 1, z + side) === null)) continue;
      let run = 1;
      while (at(x + run, z) === own && at(x + run, z + side) === null) run++;
      wall(x, z, run, true, side, own);
    }
    for (let x = 0; x < wide; x++) for (let z = 0; z < long; z++) {
      const own = at(x, z);
      if (own === null || at(x + side, z) !== null || (at(x, z - 1) === own && at(x + side, z - 1) === null)) continue;
      let run = 1;
      while (at(x, z + run) === own && at(x + side, z + run) === null) run++;
      wall(x, z, run, false, side, own);
    }
  }
  const lit = def.lighting ?? {};
  if (lit.enabled !== false) {
    const seen = new Uint8Array(cells.length), halls = [];
    for (let i = 0; i < cells.length; i++) {
      if (cells[i] === null || seen[i]) continue;
      const hall = [i];
      seen[i] = 1;
      for (let k = 0; k < hall.length; k++) { const x = hall[k] % wide, z = Math.floor(hall[k] / wide); for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { const j = (z + dz) * wide + x + dx; if (at(x + dx, z + dz) !== null && !seen[j]) { seen[j] = 1; hall.push(j); } } }
      if (lit.perRoom === false) for (const one of hall) halls.push([one]); else halls.push(hall);
    }
    halls.sort((a, b) => b.length - a.length || a[0] - b[0]);
    if (halls.length > LIGHTS) console.warn(`[terrain] ${halls.length} rooms: the ${LIGHTS} largest have a light`);
    for (const hall of halls.slice(0, LIGHTS)) {
      let sx = 0, sz = 0;
      for (const one of hall) { sx += (one % wide) + 0.5; sz += Math.floor(one / wide) + 0.5; }
      sx /= hall.length; sz /= hall.length;
      let spot = hall[0], best = Infinity, reach = 0;
      for (const one of hall) { const d = Math.hypot((one % wide) + 0.5 - sx, Math.floor(one / wide) + 0.5 - sz); if (d < best) { best = d; spot = one; } }
      const cx = (spot % wide) + 0.5, cz = Math.floor(spot / wide) + 0.5, height = lit.height ?? high * 0.9;
      for (const one of hall) reach = Math.max(reach, (Math.hypot((one % wide) + 0.5 - cx, Math.floor(one / wide) + 0.5 - cz) + 0.7) * s);
      const range = lit.range ?? Math.hypot(reach, height) * 1.25, kind = lit.kind ?? "spot";
      out.push({ id: `rooms/light-${out.length}`, feetPosition: { x: ox + cx * s, y: oy + height, z: oz + cz * s }, tags: ["terrain", "light"], light: { kind, color: lit.color, intensity: lit.intensity ?? 1, distance: range, ...(kind === "spot" ? { angle: lit.angle ?? Math.min(80, (Math.atan2(reach, height) * 180) / Math.PI), penumbra: lit.penumbra ?? 0.3, aim: { x: 0, y: -1, z: 0 } } : {}) } });
    }
  }
  return out;
}
