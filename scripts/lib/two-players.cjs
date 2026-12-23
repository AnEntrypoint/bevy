'use strict';
const { chromium } = require('playwright-core');
const { SOFTWARE_ARGS, watchPage } = require('./game-renderer.cjs');

const SMALL = { width: 320, height: 180 };
const ARGS = ['--no-proxy-server', '--no-sandbox', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns', ...SOFTWARE_ARGS];

const timeFrames = () => {
  const held = Number(/^held:(\d+)$/.exec(window.name)?.[1] || 0);
  const gaps = (window.__frameGaps = []);
  const ask = window.requestAnimationFrame.bind(window);
  let last = null;
  window.requestAnimationFrame = (work) => ask((at) => {
    const began = performance.now();
    if (last !== null) gaps.push(began - last);
    last = began;
    work(at);
    while (performance.now() - began < held);
  });
};

const openPlayer = async (viewport = SMALL) => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH || process.env.CHROMIUM || undefined, headless: true, args: ARGS });
  const context = await browser.newContext({ viewport });
  await context.addInitScript(timeFrames);
  await watchPage(context);
  return { browser, context };
};

const holdFrames = (page, ms) => page.evaluate((held) => { window.name = held ? 'held:' + held : ''; }, ms);

const framesOf = (page) => page.evaluate(() => {
  const gaps = (window.__frameGaps || []).slice().sort((one, two) => one - two);
  const at = (share) => Math.round(gaps[Math.min(gaps.length - 1, Math.floor(gaps.length * share))] ?? 0);
  return { frames: gaps.length, median: at(0.5), p90: at(0.9), longest: at(1) };
}).catch(() => null);

module.exports = { SMALL, framesOf, holdFrames, openPlayer };
