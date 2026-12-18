'use strict';

const { ATTACH_LINES, COLLECT_CODE, errorVerdict } = require('./page-errors.cjs');

const MASKS = { none: 0, noise: 1, splat: 2, atmo: 4, shadow: 8 };
const SETTLE_MS = Number(process.env.MATRIX_SETTLE_MS || 240000);
const TOGGLE_SETTLE_MS = Number(process.env.MATRIX_TOGGLE_SETTLE_MS || 60000);
const WINDOW_MS = Number(process.env.MATRIX_WINDOW_MS || 12000);

function toggleCode(mask) {
  return `await state.page.evaluate((m) => window.__setTermSkip(m), ${mask});
await new Promise((r) => setTimeout(r, ${WINDOW_MS}));
const snap = await state.page.evaluate(() => {
  const s = window.__gpuCallsSnapshot || {};
  return { frames: s.frames || 0, sampled: s.gpuSampledFrames || 0, timing: s.gpuTimingEnabled === true, gpuMs: s.gpuMs || {}, pipes: window.__pipelineStats ? JSON.parse(JSON.stringify(window.__pipelineStats)) : null, skip: window.__termSkipApplied === undefined ? null : window.__termSkipApplied };
});
return 'RESULT ' + JSON.stringify(snap);`;
}

function row(gpu, pose, term, snap) {
  const ms = snap.gpuMs || {};
  const mainOpaque = typeof ms.main_opaque_pass_3d === 'number' ? ms.main_opaque_pass_3d : null;
  const total = Object.values(ms).reduce((a, b) => a + (typeof b === 'number' ? b : 0), 0);
  return { gpu, pose, term, mainOpaqueMs: mainOpaque, totalGpuMs: Math.round(total * 1000) / 1000, frames: snap.frames, sampled: snap.sampled, timing: snap.timing, pipes: snap.pipes };
}

function runPoseMatrix({ exec, sess, settleProbe, startPose, base, poses, terms, gpu, log }) {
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
    for (const term of terms) {
      const mask = MASKS[term];
      if (mask === undefined) throw new Error('unknown term ' + term);
      const snap = JSON.parse(exec(s, toggleCode(mask), WINDOW_MS + 90000));
      const after = settleProbe(s, TOGGLE_SETTLE_MS);
      const r = row(gpu, pose, term, snap);
      r.settled = after.settled;
      rows.push(r);
      log('MATRIX-ROW ' + JSON.stringify(r));
    }
    const verdict = errorVerdict(JSON.parse(exec(s, COLLECT_CODE, 60000)));
    log('PAGE_ERRORS ' + gpu + ' ' + pose + ' ' + JSON.stringify(verdict));
    if (!verdict.pass) errors.push({ gpu, pose, errors: verdict.lines });
  }
  return { rows, errors, pass: errors.length === 0 && rows.every((r) => r.settled && r.mainOpaqueMs !== null) };
}

module.exports = { MASKS, runPoseMatrix, row };
