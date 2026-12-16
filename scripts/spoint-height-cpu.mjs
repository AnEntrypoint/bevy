import path from 'node:path';

const src = process.env.SPOINT_SRC || '/workspace/spoint/packages/mapspinner/src';
const { createHeightSampler } = await import(path.join(src, 'height-cpu.js'));
const dirsOnly = process.argv[2] === '--dirs';
const bookmark = [-23872.766364780146, 15505.456674431809, 57116.34447948355];
const norm = (v) => { const l = Math.hypot(v[0], v[1], v[2]); return [v[0] / l, v[1] / l, v[2] / l]; };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const ground = norm(bookmark);
const east = norm(cross([0, 1, 0], ground));
const north = cross(ground, east);
const offsets = [-2000, 0, 2000];
const dirs = [];
for (const n of offsets) for (const e of offsets) {
  const r = 63600000 / 1000;
  dirs.push(norm([ground[0] * 6360000 + east[0] * e + north[0] * n, ground[1] * 6360000 + east[1] * e + north[1] * n, ground[2] * 6360000 + east[2] * e + north[2] * n]));
}
if (process.env.GEO_MODE === 'forward') {
  const fwd = [-0.16960090992862883, -0.9667316306345396, 0.1914823377809687];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const f0 = dot(fwd, ground);
  const heading = norm([fwd[0] - f0 * ground[0], fwd[1] - f0 * ground[1], fwd[2] - f0 * ground[2]]);
  const side = norm(cross(ground, heading));
  dirs.length = 0;
  for (const km of [5, 10, 20, 40, 80, 120]) for (const lat of [-20, 0, 20]) {
    const theta = km / 6360;
    const phi = (lat * Math.PI) / 180;
    const h = [heading[0] * Math.cos(phi) + side[0] * Math.sin(phi), heading[1] * Math.cos(phi) + side[1] * Math.sin(phi), heading[2] * Math.cos(phi) + side[2] * Math.sin(phi)];
    dirs.push(norm([ground[0] * Math.cos(theta) + h[0] * Math.sin(theta), ground[1] * Math.cos(theta) + h[1] * Math.sin(theta), ground[2] * Math.cos(theta) + h[2] * Math.sin(theta)]));
  }
}
if (dirsOnly) { process.stdout.write(JSON.stringify(dirs) + '\n'); process.exit(0); }
const sampler = createHeightSampler({ seed: 1337, radius: 63600, reliefScale: 0.001, hashVersion: 2 });
const heights = dirs.map((d) => sampler.heightAt(d));
process.stdout.write(JSON.stringify({ dirs, heights }) + '\n');
