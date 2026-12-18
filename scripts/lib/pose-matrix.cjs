'use strict';

const { ATTACH_LINES, COLLECT_CODE, errorVerdict } = require('./page-errors.cjs');

const SETTLE_MS = Number(process.env.MATRIX_SETTLE_MS || 240000);
const WINDOW_MS = Number(process.env.MATRIX_WINDOW_MS || 6000);
const WINDOWS = Number(process.env.MATRIX_WINDOWS || 3);

function sampleCode() {
  return `await new Promise((r) => setTimeout(r, ${WINDOW_MS}));
const snap = await state.page.evaluate(() => {
  const s = window.__gpuCallsSnapshot || {};
  return { frames: s.frames || 0, sampled: s.gpuSampledFrames || 0, timing: s.gpuTimingEnabled === true, gpuMs: s.gpuMs || {} };
});
return 'RESULT ' + JSON.stringify(snap);`;
}

function median(values) {
  const v = values.filter((x) => typeof x === 'number').sort((a, b) => a - b);
  if (!v.length) return null;
  const m = Math.floor(v.length / 2);
  return v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2;
}

function mainOpaque(snap) {
  const ms = snap.gpuMs || {};
  return typeof ms.main_opaque_pass_3d === 'number' ? ms.main_opaque_pass_3d : null;
}

function shotCode(path) {
  return `await state.page.locator('canvas').first().screenshot({ path: ${JSON.stringify(path)}, timeout: 120000 });
return 'RESULT shot';`;
}

function runPoseMatrix({ exec, sess, settleProbe, startPose, base, poses, gpu, shotDir, log }) {
  const rows = [];
  const errors = [];
  for (const pose of poses) {
    const s = sess;
    exec(s, startPose(base + '&pose=' + pose + '&still=1&freeze=1', ATTACH_LINES), 60000);
    const settle = settleProbe(s, SETTLE_MS);
    log('MATRIX-SETTLE ' + gpu + ' ' + pose + ' ' + JSON.stringify(settle));
    if (!settle.settled) {
      errors.push({ gpu, pose, error: 'UNSETTLED' });
      continue;
    }
    const windows = [];
    for (let w = 0; w < WINDOWS; w++) {
      const snap = JSON.parse(exec(s, sampleCode(), WINDOW_MS + 90000));
      windows.push({ mainOpaqueMs: mainOpaque(snap), frames: snap.frames, sampled: snap.sampled, timing: snap.timing });
    }
    if (shotDir) exec(s, shotCode(shotDir + '/shot-' + gpu + '-' + pose + '.png'), 150000);
    const med = median(windows.map((x) => x.mainOpaqueMs));
    const row = { gpu, pose, medianMainOpaqueMs: med, windowsMs: windows.map((x) => x.mainOpaqueMs) };
    rows.push(row);
    log('MATRIX-ROW ' + JSON.stringify(row));
    const verdict = errorVerdict(JSON.parse(exec(s, COLLECT_CODE, 60000)));
    log('PAGE_ERRORS ' + gpu + ' ' + pose + ' ' + JSON.stringify(verdict));
    if (!verdict.pass) errors.push({ gpu, pose, errors: verdict.lines });
  }
  return { rows, errors, pass: errors.length === 0 && rows.every((r) => r.medianMainOpaqueMs !== null) };
}

module.exports = { runPoseMatrix, median };
