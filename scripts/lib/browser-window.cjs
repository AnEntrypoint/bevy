'use strict';

const HEADLESS = Boolean(process.env.CI) || !process.env.DISPLAY;
const HEADLESS_ARGS = HEADLESS ? ['--headless=new'] : [];
const CHROMIUM = HEADLESS ? undefined : '/usr/bin/chromium';
const NVIDIA_ICD = '/usr/share/vulkan/icd.d/nvidia_icd.json';

if (!HEADLESS && require('node:fs').existsSync(NVIDIA_ICD)) {
  for (const name of ['VK_ICD_FILENAMES', 'VK_DRIVER_FILES', 'GPU_CHROME_ICD']) process.env[name] ||= NVIDIA_ICD;
}

module.exports = { CHROMIUM, HEADLESS, HEADLESS_ARGS };
