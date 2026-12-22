import path from 'node:path';

const src = process.env.SPOINT_SRC || '/workspace/spoint/packages/mapspinner/src';
const trans = await import(path.join(src, 'atmosphere-transmittance-lut.js'));
const { ATM_BOTTOM: BOT, ATM_TOP: TOP, ATM_RAYLEIGH: RAY, ATM_RAYLEIGH_H: RH, ATM_MIE_H: MH, ATM_MIE_EXT: MEXT } = trans;
const RADIUS_M = Number(process.env.PLANET_RADIUS_M || 63600);
const MIE_SCAT = 0.003996, MIE_G = 0.8, SOLAR = [1.474, 1.8504, 1.91198], BLEND_MU = 0.006, MARCH = 8;
const HALO = [0.32, 0.55, 1.0], HALO_GAIN = 0.03, TINT = [0.82, 0.95, 1.22], LUMA = [0.2126, 0.7152, 0.0722];
const RHO_MAX = Math.sqrt(TOP * TOP - BOT * BOT);
const lut = trans.bakeTransmittanceLUT(trans.LUT_WIDTH, trans.LUT_HEIGHT);
const channels = lut.data.length / (lut.width * lut.height);
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const smoothstep = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const toTop = (r, mu) => Math.max(-r * mu + Math.sqrt(Math.max(r * r * (mu * mu - 1) + TOP * TOP, 0)), 0);
const toGround = (r, mu) => -r * mu - Math.sqrt(Math.max(r * r * (mu * mu - 1) + BOT * BOT, 0));
const transmittance = (r, mu) => {
  const rho = Math.sqrt(Math.max(r * r - BOT * BOT, 0));
  const near = TOP - r, far = rho + RHO_MAX;
  const fx = clamp(rho / RHO_MAX, 0, 1) * lut.width - 0.5, fy = clamp((toTop(r, mu) - near) / (far - near), 0, 1) * lut.height - 0.5;
  const x = Math.floor(fx), y = Math.floor(fy), tx = fx - x, ty = fy - y;
  const at = (px, py, c) => lut.data[(clamp(py, 0, lut.height - 1) * lut.width + clamp(px, 0, lut.width - 1)) * channels + c];
  return [0, 1, 2].map((c) => (at(x, y, c) * (1 - tx) + at(x + 1, y, c) * tx) * (1 - ty) + (at(x, y + 1, c) * (1 - tx) + at(x + 1, y + 1, c) * tx) * ty);
};
const toSun = (p, sun) => {
  const r = Math.hypot(...p), mu = dot(p, sun) / r, h = -Math.sqrt(Math.max(1 - (BOT * BOT) / (r * r), 0));
  return transmittance(r, mu).map((v) => v * smoothstep(h - 0.035, h + 0.005, mu));
};
const haloShape = (t0) => smoothstep(0, 0.06, t0) * (1 - smoothstep(0.25, 1.6, t0));
export const halos = {
  reference: (r, mu, t0) => (mu < 0 ? haloShape(t0) : 0),
  ours: (r, mu, t0) => {
    const dip = Math.max(Math.sqrt(Math.max(1 - (BOT * BOT) / (r * r), 0)), 1e-4);
    return (1 - smoothstep(0, Math.min(2 * dip, 0.09), mu)) * haloShape(t0);
  },
};
const colour = (altitudeM, mu, azimuth, elevation, halo) => {
  const r = BOT * (1 + altitudeM / RADIUS_M), camera = [0, r, 0];
  const s = Math.sqrt(1 - mu * mu), ray = [s * Math.cos(azimuth), mu, s * Math.sin(azimuth)], sun = [Math.cos(elevation), Math.sin(elevation), 0];
  const tangent = -Math.sqrt(Math.max(1 - (BOT * BOT) / (r * r), 0));
  const w = smoothstep(tangent - BLEND_MU, tangent + BLEND_MU, mu);
  const end = Math.max(toGround(r, mu), 1e-3) * (1 - w) + toTop(r, mu) * w, dt = end / MARCH, nu = dot(ray, sun);
  let odR = 0, odM = 0;
  const inR = [0, 0, 0], inM = [0, 0, 0];
  for (let i = 0; i < MARCH; i++) {
    const p = camera.map((c, k) => c + ray[k] * dt * (i + 0.5)), alt = Math.hypot(...p) - BOT;
    const dR = Math.exp(-alt / RH) * dt, dM = Math.exp(-alt / MH) * dt;
    odR += dR; odM += dM;
    const sunT = toSun(p, sun);
    for (let c = 0; c < 3; c++) { const t = Math.exp(-(RAY[c] * odR + odM * MEXT)) * sunT[c]; inR[c] += t * dR; inM[c] += t * dM; }
  }
  const rayleigh = (3 / (16 * Math.PI)) * (1 + nu * nu);
  const mie = (3 / (8 * Math.PI)) * (1 - MIE_G ** 2) / (2 + MIE_G ** 2) * (1 + nu * nu) / Math.max(1 + MIE_G ** 2 - 2 * MIE_G * nu, 1e-4) ** 1.5;
  const t0 = (r * Math.sqrt(1 - mu * mu) - BOT) / (TOP - BOT);
  const limb = camera.map((c, k) => c - ray[k] * r * mu), size = Math.hypot(...limb);
  const glow = HALO_GAIN * halo(r, mu, t0) * (smoothstep(-0.5, 0.6, dot(limb, sun) / size) * 0.75 + 0.25);
  const exposure = 48 + (14 - 48) * clamp(sun[1], 0, 1);
  const aces = [0, 1, 2].map((c) => {
    const v = (SOLAR[c] * (inR[c] * RAY[c] * rayleigh + inM[c] * MIE_SCAT * mie) + HALO[c] * glow) * TINT[c] * exposure;
    return clamp((v * (v * 2.51 + 0.03)) / (v * (v * 2.43 + 0.59) + 0.14), 0, 1);
  });
  const luma = dot(aces, LUMA);
  return aces.map((v) => clamp(luma + (v - luma) * 1.3, 0, 1) ** (1 / 2.2));
};
export const saturation = (c) => { const top = Math.max(...c); return top > 0 ? (top - Math.min(...c)) / top : 0; };
export { colour, BOT, TOP, RADIUS_M };

if (process.argv[1] === new URL(import.meta.url).pathname) {
  const altitudes = (process.argv[2] || '2,60').split(',').map(Number);
  const elevations = (process.argv[3] || '10,25,45,70').split(',').map(Number);
  const pitches = [20, 12, 8, 5, 3, 2, 1, 0.5, 0.1, -0.1, -0.3, -0.5, -0.8, -1.2, -1.6, -2, -2.3, -2.5];
  for (const altitude of altitudes) {
    const horizon = -Math.acos(RADIUS_M / (RADIUS_M + altitude)) * 180 / Math.PI;
    for (const elevation of elevations) {
      console.log(`altitude ${altitude} m, sun ${elevation} deg, sea horizon ${horizon.toFixed(2)} deg: pitch, saturation reference / ours (azimuth 90), colours`);
      for (const pitch of pitches.filter((p) => p >= horizon)) {
        const mu = Math.sin((pitch * Math.PI) / 180);
        const pair = [halos.reference, halos.ours].map((halo) => colour(altitude, mu, Math.PI / 2, (elevation * Math.PI) / 180, halo));
        console.log(`  ${String(pitch).padStart(5)}  ${pair.map((c) => saturation(c).toFixed(2)).join(' / ')}  ${pair.map((c) => c.map((v) => Math.round(v * 255)).join(',')).join('  ')}`);
      }
    }
  }
}
