'use strict';
const fs = require('fs');
const path = require('path');

const BUILDS = { webgpu: 'bevy-game-wasm', webgl2: 'bevy-game-gl' };
const BACKENDS = { webgpu: 'BrowserWebGpu', webgl2: 'Gl' };
const SOFTWARE_ARGS = [
  '--use-angle=swiftshader',
  '--enable-unsafe-swiftshader',
  '--enable-unsafe-webgpu',
  '--use-webgpu-adapter=swiftshader',
  '--enable-features=Vulkan,WebGPU',
  '--use-vulkan=swiftshader',
  '--disable-vulkan-surface',
  '--ignore-gpu-blocklist',
];

const known = (renderer) => {
  if (!BUILDS[renderer]) throw new Error('no such renderer: ' + renderer + ' (webgpu or webgl2)');
  return renderer;
};

const rendererOf = (variable, fallback) => known(process.env[variable] || fallback);

const PACKS = ['moba', 'bota'];

const packOf = () => {
  const pack = process.env.GAME_PACK || 'moba';
  if (!PACKS.includes(pack)) throw new Error('no such game: ' + pack + ' (moba or bota)');
  return pack;
};

const packFiles = (pack) => ['packs/' + pack + '/' + pack + '.osdt', 'packs/' + pack + '/attr_rules.txt'];

const PLANET_FILES = { webgpu: ['planet-host.mjs', 'pump-worker.js', 'planet-terrain.gz.bin'], webgl2: [] };

const missingBuildFiles = (dir, renderers, packs = ['moba']) => ['index.html', 'renderer.mjs', ...packs.flatMap(packFiles), ...renderers.flatMap((name) => [BUILDS[known(name)] + '.js', BUILDS[name] + '_bg.wasm', ...PLANET_FILES[name]])]
  .filter((name) => !fs.existsSync(path.join(dir, name)));

const withRenderer = (url, renderer) => {
  const address = new URL(url);
  address.searchParams.set('renderer', known(renderer));
  return address.href;
};

const watchPage = (pages) => pages.addInitScript(() => { window.__watchPage = true; });

const readRenderer = (page) => page.evaluate(() => ({
  renderer: document.body.dataset.renderer || null,
  reason: document.body.dataset.rendererReason || '',
  lost: document.body.dataset.rendererLost || '',
  backend: (window.__scene && window.__scene.backend) || null,
})).catch((error) => ({ renderer: null, reason: String(error).slice(0, 200), lost: '', backend: null }));

const rendererFault = (seen, wanted) => {
  if (seen.renderer !== wanted) return 'the page loaded ' + seen.renderer + ' instead of ' + wanted + (seen.reason ? ' (' + seen.reason + ')' : '');
  if (seen.lost) return 'the ' + wanted + ' device was lost: ' + seen.lost;
  if (seen.backend !== BACKENDS[wanted]) return 'bevy draws with ' + seen.backend + ' instead of ' + BACKENDS[wanted];
  return null;
};

module.exports = { SOFTWARE_ARGS, packOf, rendererOf, missingBuildFiles, withRenderer, watchPage, readRenderer, rendererFault };
