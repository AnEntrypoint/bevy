#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const { withGateWitness } = require('./lib/playwriter-witness.cjs');

const repo = path.resolve(__dirname, '..');
const gateDir = process.env.GATE_PROJECT_DIR || '/data/workspace/tmp/gate-nv-bevy';
process.env.GATE_PROJECT_DIR = gateDir;
process.env.PLAYWRITER_BIN = process.env.PLAYWRITER_BIN || '/data/workspace/tools/gm/.gmnew/pw/versions/30e9ee948473dc21571876dac306ed067d7a0f83/bin';
process.env.GPU_CHROME_ICD = process.env.GPU_CHROME_ICD || '/usr/share/vulkan/icd.d/nvidia_icd.json';
process.env.PLAYWRITER_BROWSER_PATH = process.env.PLAYWRITER_BROWSER_PATH || '/data/cache/bin/chromium';
process.env.DISPLAY = process.env.DISPLAY || ':1.0';
process.env.PLAYWRITER_CLIENTLESS_MS = process.env.PLAYWRITER_CLIENTLESS_MS || '900000';
process.env.XAUTHORITY = process.env.XAUTHORITY || '/data/cache/srt-desktop/instances/desk1/xauth';
const port = Number(process.env.PORT || 8092);
const expectations = (process.env.GLTF_MODELS || 'abaddon-skinned.glb:loaded,ancient-of-lore-lowpoly.glb:loaded,aid-cane-blind.glb:failed').split(',').map((entry) => { const [name, expected] = entry.split(':'); return { name, expected: expected || 'loaded' }; });
const models = expectations.map((entry) => entry.name);
const cacheDir = process.env.GLTF_CACHE || 'gltf-cache-rgba8';
const query = process.env.GLTF_QUERY || '&still=1';
const outPath = path.join(repo, 'target', 'witness', 'gltf-witness.json');

const snippet = (pageBase, name) => {
  const model = '/target/' + cacheDir + '/' + name;
  const url = pageBase + '?model=' + encodeURIComponent(model) + query;
  return "return 'RESULT ' + JSON.stringify(await (async () => { const page = await context.newPage(); const started = Date.now(); let last = null; try { await page.goto(" + JSON.stringify(url) + ", { waitUntil: 'domcontentloaded' }); while (Date.now() - started < 150000) { last = await page.evaluate(() => { const el = document.querySelector('#app-status'); return { ready: window.__BEVY_WASM_READY === true, model: el ? el.getAttribute('data-model-state') : null, path: el ? el.getAttribute('data-model-path') : null, detail: el ? el.getAttribute('data-model-detail') : null, appReady: el ? el.getAttribute('data-app-ready') : null, status: el ? el.textContent.trim().slice(0, 160) : null, blocker: document.querySelector('#boot-error') ? document.querySelector('#boot-error').textContent.slice(0, 200) : null }; }).catch(() => null); if (last && (last.model === 'loaded' || last.model === 'failed')) break; await new Promise((resolve) => setTimeout(resolve, 1000)); } } finally { await page.close().catch(() => {}); } return { name: " + JSON.stringify(name) + ", ms: Date.now() - started, last }; })());";
};

(async () => {
  const { value } = await withGateWitness({ repo, port, direct: false }, async (ctx) => {
    const rows = [];
    for (const name of models) {
      const out = ctx.run(snippet(ctx.pageBase, name), 170000);
      const line = String(out).split('\n').find((l) => l.includes('RESULT ')) || '';
      let row;
      try { row = JSON.parse(line.slice(line.indexOf('RESULT ') + 7)); } catch (error) { row = { name, error: 'no RESULT line: ' + String(out).slice(-300) }; }
      rows.push(row);
    }
    return rows;
  });
  const rows = value || [];
  const verdicts = expectations.map((entry) => {
    const row = rows.find((r) => r.name === entry.name) || {};
    const state = row.last ? row.last.model : null;
    const detail = row.last && row.last.detail ? row.last.detail : '';
    const pass = state === entry.expected && (entry.expected !== 'failed' || detail.includes('colormap.ktx2'));
    return { name: entry.name, expected: entry.expected, state, detail, pass };
  });
  const ok = verdicts.every((v) => v.pass);
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, JSON.stringify({ ok, verdicts, rows }, null, 1));
  for (const v of verdicts) console.log('GLTF ' + v.name + ' expected ' + v.expected + ' got ' + (v.state ?? 'none') + (v.pass ? ' PASS' : ' FAIL') + (v.detail ? ' detail: ' + v.detail.slice(0, 160) : ''));
  console.log('GLTF-RESULT ' + (ok ? 'pass' : 'FAIL'));
  process.exit(ok ? 0 : 1);
})().catch((error) => { console.error('GLTF-RESULT FAIL ' + error.message); process.exit(1); });
