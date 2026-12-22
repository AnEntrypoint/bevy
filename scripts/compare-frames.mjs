import fs from "node:fs";
import path from "node:path";
import { decodePng } from "./lib/png.mjs";

const args = process.argv.slice(2);
const flag = (name) => args.find((a) => a.startsWith(`--${name}=`))?.slice(name.length + 3);
const [refDir, candDir, tolArg] = args.filter((a) => !a.startsWith("--"));
if (!refDir || !candDir) {
  console.error("usage: compare-frames.mjs <reference-dir> <candidate-dir> [mean-abs-tolerance] [--grid=COLSxROWS] [--region-tol=N] [--regions]");
  process.exit(2);
}
const tolerance = Number(tolArg ?? 0.5);
const grid = flag("grid") ? flag("grid").split("x").map(Number) : null;
if (grid && (grid.length !== 2 || grid.some((n) => !(n > 0)))) {
  console.error(`compare-frames: bad --grid=${flag("grid")}`);
  process.exit(2);
}
const regionTolerance = Number(flag("region-tol") ?? tolerance);
const regionsMode = args.includes("--regions");
const regionResults = [];
const names = fs.readdirSync(refDir).filter((f) => /^tick-\d{4}\.png$/.test(f)).sort();
if (names.length === 0) {
  console.error(`compare-frames: no tick-NNNN.png in ${refDir}`);
  process.exit(2);
}

function regionErrors(a, b, [cols, rows]) {
  const sums = new Float64Array(cols * rows);
  const counts = new Float64Array(cols * rows);
  for (let y = 0; y < a.h; y++) {
    const ra = a.rows[y];
    const rb = b.rows[y];
    const cy = Math.floor((y * rows) / a.h);
    for (let x = 0; x < a.w; x++) {
      const cell = cy * cols + Math.floor((x * cols) / a.w);
      for (let c = 0; c < 3; c++) {
        sums[cell] += Math.abs(ra[x * a.ch + c] - rb[x * a.ch + c]);
      }
      counts[cell] += 3;
    }
  }
  let worst = { mean: -1, col: 0, row: 0 };
  sums.forEach((sum, cell) => {
    const mean = sum / counts[cell];
    if (mean > worst.mean) worst = { mean, col: cell % cols, row: Math.floor(cell / cols) };
  });
  return worst;
}

const REGION_KEYS = ["sky", "terrain", "units", "other"];
const REGION_LABELS = { sky: "sky top 30%", terrain: "terrain", units: "units", other: "other" };

function classifyRegions(ref, boxes) {
  const H = ref.h;
  const W = ref.w;
  const ch = ref.ch;
  const n = H * W;
  const sky = new Uint8Array(n);
  const units = new Uint8Array(n);
  const terrain = new Uint8Array(n);
  const other = new Uint8Array(n);
  const skyRows = Math.floor(0.3 * H);
  for (let y = 0; y < H; y++) {
    const row = ref.rows[y];
    for (let x = 0; x < W; x++) {
      const i = y * W + x;
      if (y < skyRows) sky[i] = 1;
      const r = row[x * ch];
      const g = row[x * ch + 1];
      const b = row[x * ch + 2];
      if (g > b + 15 && g > r && (r + g + b) / 3 > 30) terrain[i] = 1;
    }
  }
  for (const entry of boxes) {
    const [x0, y0, x1, y1] = entry.box;
    const ys = Math.max(0, Math.trunc(y0));
    const ye = Math.min(H, Math.ceil(y1));
    const xs = Math.max(0, Math.trunc(x0));
    const xe = Math.min(W, Math.ceil(x1));
    for (let y = ys; y < ye; y++) {
      for (let x = xs; x < xe; x++) units[y * W + x] = 1;
    }
  }
  for (let i = 0; i < n; i++) {
    if (sky[i] || units[i]) terrain[i] = 0;
    other[i] = sky[i] || terrain[i] || units[i] ? 0 : 1;
  }
  return { sky, terrain, units, other };
}

function regionErrorSums(ref, cand, masks) {
  const H = ref.h;
  const W = ref.w;
  const ch = ref.ch;
  const count = {};
  const sums = {};
  for (const key of REGION_KEYS) {
    count[key] = 0;
    sums[key] = [0, 0, 0];
  }
  let total = 0;
  for (let y = 0; y < H; y++) {
    const ra = ref.rows[y];
    const rb = cand.rows[y];
    for (let x = 0; x < W; x++) {
      const i = y * W + x;
      const d = [0, 1, 2].map((c) => Math.abs(ra[x * ch + c] - rb[x * ch + c]));
      total += d[0] + d[1] + d[2];
      for (const key of REGION_KEYS) {
        if (!masks[key][i]) continue;
        count[key] += 1;
        for (let c = 0; c < 3; c++) sums[key][c] += d[c];
      }
    }
  }
  return { total, count, sums, pixels: H * W };
}

function reportRegions(ref, cand, name, boxes, hasState) {
  const masks = classifyRegions(ref, boxes);
  const stats = regionErrorSums(ref, cand, masks);
  const source = boxes.length ? "projected boxes" : "no boxes (state missing)";
  const labels = Object.assign({}, REGION_LABELS, { units: "units (" + source + ", " + boxes.length + ")" });
  const overall = stats.total / (stats.pixels * 3);
  console.log(name + " regions: MAE overall " + overall.toFixed(2) + (hasState ? "" : " (no state JSON beside the candidate)"));
  const mae = {};
  for (const key of REGION_KEYS) {
    const cnt = stats.count[key];
    if (!cnt) continue;
    const s = stats.sums[key];
    mae[key] = (s[0] + s[1] + s[2]) / (cnt * 3);
    const channel = s.map((v) => (v / cnt).toFixed(1)).join(" ");
    console.log("  " + labels[key].padEnd(40) + " share " + ((cnt / stats.pixels) * 100).toFixed(1).padStart(5) + "%  MAE " + mae[key].toFixed(2).padStart(7) + "  channel MAE [" + channel + "]");
  }
  return { overall, mae };
}

function printRegionSummary(results) {
  const keys = ["overall", ...REGION_KEYS];
  const parts = keys.flatMap((key) => {
    const values = results.map((r) => (key === "overall" ? r.overall : r.mae[key])).filter((v) => v !== undefined);
    if (!values.length) return [];
    const mean = values.reduce((acc, v) => acc + v, 0) / values.length;
    return [key + " " + mean.toFixed(2)];
  });
  console.log("regions mean over " + results.length + " ticks (mean of per-tick MAE): " + parts.join(", "));
}
function toRgb(img) {
  if (img.ch === 3) return img;
  const rows = [];
  for (let y = 0; y < img.h; y++) {
    const src = img.rows[y];
    const dst = new Uint8Array(img.w * 3);
    for (let x = 0; x < img.w; x++) {
      dst[x * 3] = src[x * img.ch];
      dst[x * 3 + 1] = src[x * img.ch + 1];
      dst[x * 3 + 2] = src[x * img.ch + 2];
    }
    rows.push(dst);
  }
  return { w: img.w, h: img.h, ch: 3, rows };
}

let failed = 0;
for (const name of names) {
  const candFile = path.join(candDir, name);
  if (!fs.existsSync(candFile)) {
    console.log(`${name} MISSING`);
    failed += 1;
    continue;
  }
  const refImage = decodePng(path.join(refDir, name));
  const candImage = decodePng(candFile);
  const a = regionsMode ? toRgb(refImage) : refImage;
  const b = regionsMode ? toRgb(candImage) : candImage;
  if (a.w !== b.w || a.h !== b.h || a.ch !== b.ch) {
    console.log(`${name} SIZE ${a.w}x${a.h} vs ${b.w}x${b.h}`);
    failed += 1;
    continue;
  }
  let sum = 0;
  let tickFailed = false;
  for (let y = 0; y < a.h; y++) {
    const ra = a.rows[y];
    const rb = b.rows[y];
    for (let i = 0; i < a.w * a.ch; i++) {
      if (a.ch === 4 && i % 4 === 3) continue;
      sum += Math.abs(ra[i] - rb[i]);
    }
  }
  const mean = sum / (a.w * a.h * 3);
  const ok = mean <= tolerance;
  if (!ok) tickFailed = true;
  let line = `${name} mean ${mean.toFixed(3)} ${ok ? "ok" : "FAIL"}`;
  if (grid) {
    const worst = regionErrors(a, b, grid);
    const regionOk = worst.mean <= regionTolerance;
    if (!regionOk) tickFailed = true;
    line += ` region-max ${worst.mean.toFixed(3)} at ${worst.col},${worst.row} of ${grid[0]}x${grid[1]} ${regionOk ? "ok" : "FAIL"}`;
  }
  if (tickFailed) failed += 1;
  console.log(line);
  if (regionsMode) {
    const statePath = path.join(candDir, name.replace(/\.png$/, ".json"));
    const hasState = fs.existsSync(statePath);
    const boxes = hasState ? JSON.parse(fs.readFileSync(statePath, "utf8")).boxes ?? [] : [];
    regionResults.push(reportRegions(a, b, name, boxes, hasState));
  }
}
if (regionsMode && regionResults.length) printRegionSummary(regionResults);
console.log(`compare-frames: ${names.length - failed} of ${names.length} within mean absolute error ${tolerance}${grid ? ` and region tolerance ${regionTolerance}` : ""}`);
process.exit(failed ? 1 : 0);
