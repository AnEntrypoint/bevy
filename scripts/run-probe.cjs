const fs = require('fs');
const { chromium } = require('playwright-core');

const [probeFile, envText] = process.argv.slice(2);
const Probe = Object.getPrototypeOf(async function () {}).constructor;
const CHROME_ARGS = ['--no-sandbox', '--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan', '--disable-vulkan-surface', '--ignore-gpu-blocklist'];

(async () => {
  const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_PATH || '/usr/bin/google-chrome', args: CHROME_ARGS });
  try {
    const context = await browser.newContext({ viewport: { width: 960, height: 600 } });
    console.log(await new Probe('context', 'probeEnv', fs.readFileSync(probeFile, 'utf8'))(context, JSON.parse(envText)));
  } finally {
    await browser.close();
  }
})().catch((error) => { console.error(String(error && error.stack || error).slice(0, 1500)); process.exit(1); });
