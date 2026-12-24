'use strict';
const { chromium } = require('playwright-core');
const { HEADLESS } = require('./browser-window.cjs');
const { SOFTWARE_ARGS, watchPage } = require('./game-renderer.cjs');

const SMALL = { width: 320, height: 180 };
const ARGS = ['--no-proxy-server', '--no-sandbox', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns', ...SOFTWARE_ARGS];

const LEFT_AT = 'witness-left-at';

const timeFrames = (leftAt) => {
  window.__openedAt = Date.now();
  window.addEventListener('pagehide', () => localStorage.setItem(leftAt, Date.now()));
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
  const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH || process.env.CHROMIUM || undefined, headless: HEADLESS, args: ARGS });
  const context = await browser.newContext({ viewport });
  await context.addInitScript(timeFrames, LEFT_AT);
  await watchPage(context);
  return { browser, context };
};

const openingOf = (page, began) => page.evaluate((leftAt) => [Number(localStorage.getItem(leftAt)), window.__openedAt], LEFT_AT)
  .then(([left, opened]) => ({ opened, untilHiddenS: left >= began ? (left - began) / 1000 : null, untilNewPageS: (opened - began) / 1000 }));

const holdFrames = (page, ms) => page.evaluate((held) => { window.name = held ? 'held:' + held : ''; }, ms);

const framesOf = (page) => page.evaluate(() => {
  const gaps = (window.__frameGaps || []).slice().sort((one, two) => one - two);
  const at = (share) => Math.round(gaps[Math.min(gaps.length - 1, Math.floor(gaps.length * share))] ?? 0);
  return { frames: gaps.length, median: at(0.5), p90: at(0.9), longest: at(1) };
}).catch(() => null);

module.exports = { SMALL, framesOf, holdFrames, openPlayer, openingOf };
