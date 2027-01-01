'use strict';
const path = require('path'), { spawn } = require('child_process');
const bevy = path.resolve(__dirname, '../..');
const { chromium } = require(bevy + '/node_modules/playwright-core');
const { serve } = require(bevy + '/scripts/static-serve.cjs');
const { CHROME_ARGS } = require(bevy + '/scripts/kaggle/browser.cjs');

const [root, seconds = '150'] = process.argv.slice(2);
const ICD = '/usr/share/vulkan/icd.d/nvidia_icd.json';

(async () => {
  const port = 9700 + Math.floor(Math.random() * 200);
  const relay = spawn(process.execPath, [bevy + '/scripts/nostr-relay.cjs', String(port)], { stdio: 'ignore' });
  const files = await serve(path.resolve(root), { keepsSeconds: 0 });
  const browser = await chromium.launch({ executablePath: '/usr/bin/chromium', headless: false, args: [...CHROME_ARGS, '--no-proxy-server', '--mute-audio'], env: { ...process.env, VK_ICD_FILENAMES: ICD, VK_DRIVER_FILES: ICD, GPU_CHROME_ICD: ICD } });
  let failed = true;
  try {
    const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
    await page.addInitScript(() => { globalThis.__spawnMeshVerify = true; });
    await page.goto(files.url + '/index.html?relay=ws://127.0.0.1:' + port);
    const began = Date.now();
    let step = 0;
    while (Date.now() - began < Number(seconds) * 1000) {
      await new Promise((done) => setTimeout(done, 5000));
      const key = ['KeyW', 'KeyD', 'KeyS', 'KeyA'][step++ % 4];
      await page.keyboard.down(key); await new Promise((done) => setTimeout(done, 1500)); await page.keyboard.up(key);
    }
    const report = await page.evaluate(() => { const o = globalThis.__spawnMesh; return o && { compared: [...o.compared], differed: o.differed.length, refused: [...o.refused], diagnosed: o.diagnosed, sent: o.sent, landed: o.landed, proofs: o.proofs, waiting: o.waiting }; });
    console.log(JSON.stringify(report, null, 1));
    failed = !report || report.sent === 0 || report.differed > 0 || report.refused.length > 0;
  } finally { await browser.close(); await files.close(); relay.kill(); }
  process.exit(failed ? 1 : 0);
})().catch((error) => { console.error(String(error).slice(0, 800)); process.exit(1); });
