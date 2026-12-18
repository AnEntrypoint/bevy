#!/usr/bin/env node
const fs = require('node:fs');
const path = require('node:path');
const { withGateWitness } = require('./lib/playwriter-witness.cjs');

const repo = path.resolve(__dirname, '..');
const port = Number(process.env.PORT || 8092);
const models = (process.env.GLTF_MODELS || 'aid-cane-blind.glb,abaddon-skinned.glb').split(',');
const cacheDir = process.env.GLTF_CACHE || 'gltf-cache-rgba8';
const query = process.env.GLTF_QUERY || '&still=1';
const outPath = path.join(repo, 'target', 'witness', 'gltf-witness.json');

const snippet = (pageBase, name) => {
  const model = '/target/' + cacheDir + '/' + name;
  const url = pageBase + '?model=' + encodeURIComponent(model) + query;
  return "return 'RESULT ' + JSON.stringify(await (async () => { const page = await context.newPage(); const started = Date.now(); let last = null; try { await page.goto(" + JSON.stringify(url) + ", { waitUntil: 'domcontentloaded' }); while (Date.now() - started < 150000) { last = await page.evaluate(() => { const el = document.querySelector('#app-status'); return { ready: window.__BEVY_WASM_READY === true, model: el ? el.getAttribute('data-model-state') : null, path: el ? el.getAttribute('data-model-path') : null }; }).catch(() => null); if (last && (last.model === 'loaded' || last.model === 'failed')) break; await new Promise((resolve) => setTimeout(resolve, 1000)); } } finally { await page.close().catch(() => {}); } return { name: " + JSON.stringify(name) + ", ms: Date.now() - started, last }; })());";
};

(async () => {
  const { value } = await withGateWitness({ repo, port }, async (ctx) => {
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
  const ok = rows.length === models.length && rows.every((row) => row.last && row.last.model === 'loaded');
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, JSON.stringify({ ok, rows }, null, 1));
  for (const row of rows) console.log('GLTF ' + (row.name || '?') + ' ' + (row.last ? row.last.model : 'no state') + ' ' + (row.ms ?? '') + 'ms');
  console.log('GLTF-RESULT ' + (ok ? 'pass' : 'FAIL'));
  process.exit(ok ? 0 : 1);
})().catch((error) => { console.error('GLTF-RESULT FAIL ' + error.message); process.exit(1); });
