'use strict';
const path = require('path');
const { HEADLESS } = require('./lib/browser-window.cjs');
const { serve } = require('./static-serve.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');

(async () => {
  const exe = process.env.CHROMIUM || '/data/cache/bin/chromium';
  const browser = process.env.CDP_URL ? await chromium.connectOverCDP(process.env.CDP_URL) : await chromium.launch({ executablePath: exe, headless: HEADLESS, args: ['--no-sandbox'] });
  const results = [];
  const errors = [];
  try {
    const page = await browser.newPage({ viewport: { width: 900, height: 700 } });
    page.on('pageerror', (e) => errors.push(e.message));
    const srv = await serve(path.join(__dirname, '..'));
    await page.goto(srv.url + '/web/platform/index.html');
    const check = (name, cond) => results.push([name, !!cond]);

    check('a styled box renders with its classes', (await page.locator('.box.card.wide').count()) === 1);
    check('the first-act prompt shows before any action', (await page.locator('.first-act').count()) === 1);

    const card = page.locator('.card.wide');
    await card.hover();
    check('hover state is set while the pointer is over the box', (await card.getAttribute('data-hovered')) === 'true');

    const box = await card.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    check('a press box shows its pressed state', await card.evaluate((el) => el.classList.contains('pressed')));
    await page.mouse.up();
    check('the pressed state clears on release', !(await card.evaluate((el) => el.classList.contains('pressed'))));
    check('the first action dismisses the prompt', (await page.locator('.first-act').count()) === 0);

    const scrolled = await page.locator('.list').evaluate((el) => { el.scrollTop = 99999; return el.scrollTop; });
    check('a long list scrolls and stops at its content end', scrolled === 200);

    await page.locator('.name-field input').click();
    await page.keyboard.type('abcdefgh');
    check('text input takes text up to its limit', (await page.locator('.name-field input').inputValue()) === 'abcde');

    check('backdrop blur is applied by style', (await card.evaluate((el) => getComputedStyle(el).backdropFilter)).includes('blur'));
    check('the cursor style is applied', (await card.evaluate((el) => getComputedStyle(el).cursor)) === 'pointer');
    check('a world box is placed on a plane with a transform', (await page.locator('.sign').evaluate((el) => getComputedStyle(el).transform)) !== 'none');
    check('the HUD is fixed to the viewport', (await page.locator('.hud').evaluate((el) => getComputedStyle(el).position)) === 'fixed');
    await page.locator('.lock-box').click();
    const locked = await page.waitForFunction(() => document.pointerLockElement !== null, null, { timeout: 3000 }).then(() => true, () => false);
    check('a click on a lock box takes the pointer', locked);
    await page.locator('.haptic-box').dispatchEvent('click');
    check('a haptic box records its pulse request', (await page.evaluate(() => (window.__haptics || []).length)) === 1 && (await page.evaluate(() => window.__haptics[0].strength)) === 40);
    check('the platform renderer shows no splash', (await page.locator('.splash').count()) === 0);
    check('no page errors', errors.length === 0);
  } finally {
    if (!process.env.CDP_URL) { await browser.close(); } else { for (const c of browser.contexts()) for (const p of c.pages()) if (p.url().startsWith('http://127.0.0.1')) await p.close(); }
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  if (errors.length) process.stdout.write('errors ' + errors.join(' | ') + '\n');
  process.stdout.write(failed.length === 0 ? 'PLATFORM_DOM_PASS ' + results.length + '\n' : 'PLATFORM_DOM_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('PLATFORM_DOM_FAIL ' + e.stack + '\n'); process.exit(1); });
