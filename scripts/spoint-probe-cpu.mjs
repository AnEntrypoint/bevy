import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const src = process.env.SPOINT_SRC || '/workspace/spoint/packages/mapspinner/src';
const dumpPath = process.argv[2];
const outPath = process.argv[3];
const trans = await import(path.join(src, 'atmosphere-transmittance-lut.js'));
const scat = await import(path.join(src, 'atmosphere-scattering-lut.js'));

const { ATM_BOTTOM: BOT, ATM_TOP: TOP, ATM_RAYLEIGH: RAY, ATM_RAYLEIGH_H: RH, ATM_MIE_H: MH, ATM_MIE_EXT: MEXT } = trans;
const MIE_SCAT = 0.003996;
const MIE_G = 0.8;
const SOLAR = [1.474, 1.8504, 1.91198];
const SUN_ANGULAR_RADIUS = 0.004675;
const RHO_MAX = Math.sqrt(TOP * TOP - BOT * BOT);
const SCAT_K = 1.4;
const BLEND_MU = 0.006;
const MIE_K = (3 / (8 * Math.PI)) * (1 - MIE_G * MIE_G) / (2 + MIE_G * MIE_G);
const RAYLEIGH_PHASE_K = 3 / (16 * Math.PI);
const HALO = [0.32, 0.55, 1.0];
const MARCH = 8;

const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const smoothstep = (e0, e1, x) => { const t = clamp((x - e0) / (e1 - e0), 0, 1); return t * t * (3 - 2 * t); };
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const len = (a) => Math.hypot(a[0], a[1], a[2]);
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const scale = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
const mul = (a, b) => [a[0] * b[0], a[1] * b[1], a[2] * b[2]];
const mix = (a, b, t) => a + (b - a) * t;

const distToTop = (r, mu) => {
  const disc = r * r * (mu * mu - 1) + TOP * TOP;
  return disc < 0 ? -1 : Math.max(-r * mu + Math.sqrt(Math.max(disc, 0)), 0);
};
const distToGround = (r, mu) => -r * mu - Math.sqrt(Math.max(r * r * (mu * mu - 1) + BOT * BOT, 0));

const lutUV = (r, mu) => {
  const rho = Math.sqrt(Math.max(r * r - BOT * BOT, 0));
  const dMin = TOP - r;
  const dMax = rho + RHO_MAX;
  const v = dMax > dMin ? clamp((distToTop(r, mu) - dMin) / (dMax - dMin), 0, 1) : 0;
  return [clamp(rho / RHO_MAX, 0, 1), v];
};

const bilinear = (data, channels, w, h, layer, u, v, out) => {
  const fx = u * w - 0.5;
  const fy = v * h - 0.5;
  const x0 = Math.floor(fx), y0 = Math.floor(fy);
  const tx = fx - x0, ty = fy - y0;
  const cx = (x) => clamp(x, 0, w - 1);
  const cy = (y) => clamp(y, 0, h - 1);
  for (let c = 0; c < channels; c++) {
    const at = (x, y) => data[((layer * h + cy(y)) * w + cx(x)) * channels + c];
    const top = mix(at(x0, y0), at(x0 + 1, y0), tx);
    const bot = mix(at(x0, y0 + 1), at(x0 + 1, y0 + 1), tx);
    out[c] = mix(top, bot, ty);
  }
  return out;
};

const makeSampler = (lut, channels, w, h, layers) => ({
  transmittance(r, mu) {
    const [u, v] = lutUV(r, mu);
    return bilinear(lut.data, channels, w, h, 0, u, v, [0, 0, 0]);
  },
  scattering(r, mu, muS) {
    const t = Math.atanh(clamp(muS * Math.tanh(SCAT_K), -0.999999, 0.999999)) / SCAT_K;
    const lf = clamp(clamp((t + 1) * 0.5, 0, 1) * layers - 0.5, 0, layers - 1);
    const l0 = Math.floor(lf);
    const l1 = Math.min(l0 + 1, layers - 1);
    const [u, v] = lutUV(r, mu);
    const a = bilinear(lut.data, channels, w, h, l0, u, v, [0, 0, 0, 0]);
    const b = bilinear(lut.data, channels, w, h, l1, u, v, [0, 0, 0, 0]);
    const f = lf - l0;
    return [0, 1, 2, 3].map((i) => mix(a[i], b[i], f));
  },
});

const rayleighPhase = (nu) => (nu * nu + 1) * RAYLEIGH_PHASE_K;
const miePhase = (nu) => {
  const base = Math.max(nu * -2 * MIE_G + 1 + MIE_G * MIE_G, 1e-4);
  return (nu * nu + 1) * MIE_K / (base * Math.sqrt(base));
};

const skyRadiance = (S, camIn, ray, sun) => {
  const rIn = len(camIn);
  const dtIn = distToTop(rIn, dot(camIn, ray) / rIn);
  const camera = rIn > TOP && dtIn > 0 ? add(camIn, scale(ray, dtIn)) : camIn;
  const r = len(camera);
  const mu = dot(camera, ray) / r;
  const muTangent = -Math.sqrt(Math.max(1 - (BOT * BOT) / (r * r), 0));
  const wSky = smoothstep(muTangent - BLEND_MU, muTangent + BLEND_MU, mu);
  const dEnd = mix(Math.max(distToGround(r, mu), 1e-3), distToTop(r, mu), wSky);
  const marched = marchSteps(S, camera, ray, sun, dEnd);
  const skyVisible = distToTop(r, mu) > 0 && (rIn <= TOP || dtIn >= 0);
  const radianceBase = skyVisible ? marched.radiance : [0, 0, 0];
  const trans = skyVisible ? scale(marched.trans, wSky) : [1, 1, 1];
  const muc = dot(camIn, ray) / rIn;
  const b = rIn * Math.sqrt(Math.max(1 - muc * muc, 0));
  const t0 = (b - BOT) / (TOP - BOT);
  const halo = muc < 0 ? smoothstep(0, 0.06, t0) * (1 - smoothstep(0.25, 1.6, t0)) : 0;
  const limbDir = (() => { const d = add(camIn, scale(ray, -rIn * muc)); return scale(d, 1 / len(d)); })();
  const lit = smoothstep(-0.5, 0.6, dot(limbDir, sun)) * 0.75 + 0.25;
  const disc = dot(ray, sun) > Math.cos(SUN_ANGULAR_RADIUS) ? scale(mul(trans, SOLAR), 6.0) : [0, 0, 0];
  return [0, 1, 2].map((i) => radianceBase[i] + HALO[i] * halo * lit * 0.03 + disc[i]);
};

const marchSteps = (S, camera, ray, sun, dEnd) => {
  const nu = dot(ray, sun);
  const dt = dEnd / MARCH;
  let odR = 0, odM = 0;
  let inscatR = [0, 0, 0], inscatM = [0, 0, 0];
  let tView = [1, 1, 1];
  for (let i = 0; i < MARCH; i++) {
    const p = add(camera, scale(ray, dt * (i + 0.5)));
    const altitude = len(p) - BOT;
    const dR = Math.exp(altitude / -RH) * dt;
    const dM = Math.exp(altitude / -MH) * dt;
    odR += dR;
    odM += dM;
    tView = [0, 1, 2].map((c) => Math.exp(-(RAY[c] * odR + odM * MEXT)));
    const t = mul(tView, transmittanceToSun(S, p, sun));
    inscatR = add(inscatR, scale(t, dR));
    inscatM = add(inscatM, scale(t, dM));
  }
  const rayleigh = RAY;
  const radiance = [0, 1, 2].map((c) => SOLAR[c] * (inscatR[c] * rayleigh[c] * rayleighPhase(nu) + inscatM[c] * MIE_SCAT * miePhase(nu)));
  return { radiance, trans: tView };
};

const transmittanceToSun = (S, p, sun) => {
  const r = len(p);
  const mu = dot(p, sun) / r;
  const muH = -Math.sqrt(Math.max(1 - (BOT * BOT) / (r * r), 0));
  return scale(S.transmittance(r, mu), smoothstep(muH - 0.035, muH + 0.005, mu));
};

const dump = JSON.parse(readFileSync(dumpPath, 'utf8'));
const transLut = trans.bakeTransmittanceLUT(trans.LUT_WIDTH, trans.LUT_HEIGHT);
const transChannels = transLut.data.length / (transLut.width * transLut.height);
const scatLut = scat.bakeScatteringLUT(scat.SCAT_LUT_WIDTH, scat.SCAT_LUT_HEIGHT, scat.SCAT_LUT_LAYERS, undefined, transLut);
const scatChannels = scatLut.data.length / (scatLut.width * scatLut.height * scatLut.layers);
const S = {
  transmittance: makeSampler(transLut, transChannels, transLut.width, transLut.height, 1).transmittance,
  scattering: makeSampler(scatLut, scatChannels, scatLut.width, scatLut.height, scatLut.layers).scattering,
};

const stats = (values) => {
  const v = values.slice().sort((a, b) => a - b);
  const at = (q) => v[Math.min(v.length - 1, Math.floor(q * v.length))];
  return { n: v.length, max: v[v.length - 1], p99: at(0.99), p50: at(0.5), mean: v.reduce((a, b) => a + b, 0) / v.length };
};

const transRel = [];
for (const [r, mu, ...want] of dump.transmittance) {
  const got = S.transmittance(r, mu);
  for (let c = 0; c < 3; c++) transRel.push(Math.abs(got[c] - want[c]) / Math.max(Math.abs(want[c]), 1e-3));
}
const scatRel = [];
for (const [r, mu, muS, ...want] of dump.scattering) {
  const got = S.scattering(r, mu, muS);
  for (let c = 0; c < 4; c++) scatRel.push(Math.abs(got[c] - want[c]) / Math.max(Math.abs(want[c]), 1e-3));
}

const poses = dump.poses.map((pose) => {
  const sun = pose.sun;
  const k = trans.ATM_BOTTOM / dump.radius;
  const camIn = pose.position.map((c) => c * k);
  const rel = [];
  let outside = 0, n = 0, worst = 0;
  pose.pixels.forEach((px) => {
    const [rx, ry, rz, bR, bG, bB] = px;
    const ray = [rx, ry, rz];
    const got = skyRadiance(S, camIn, ray, sun);
    const want = [bR, bG, bB];
    let bad = false;
    for (let c = 0; c < 3; c++) {
      const d = Math.abs(got[c] - want[c]);
      rel.push(d / Math.max(Math.abs(want[c]), 1e-6));
      if (d > 0.01 * Math.abs(want[c]) + 0.001) bad = true;
      worst = Math.max(worst, d);
    }
    n += 1;
    if (bad) outside += 1;
  });
  return { name: pose.name, pixels: n, outsideBevyTolerance: outside, relative: stats(rel), worstAbs: worst };
});

const result = {
  spointBake: { transmittance: { width: transLut.width, height: transLut.height, channels: transChannels }, scattering: { width: scatLut.width, height: scatLut.height, layers: scatLut.layers, channels: scatChannels } },
  transmittanceRelative: stats(transRel),
  scatteringRelative: stats(scatRel),
  probe: poses,
};
writeFileSync(outPath, JSON.stringify(result, null, 2));
process.stdout.write(JSON.stringify(result) + '\n');
