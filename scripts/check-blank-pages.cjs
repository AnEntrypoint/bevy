'use strict';
const path = require('path');
const { HEADLESS } = require('./lib/browser-window.cjs');
const { serve } = require('./static-serve.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || '/data/cache/npm-global/lib/node_modules/rea-agents/node_modules/playwright-core');
const { closeBlankPages } = require('./blank-pages.cjs');

(async () => {
  const browser = process.env.CDP_URL ? await chromium.connectOverCDP(process.env.CDP_URL) : await chromium.launch({ executablePath: process.env.CHROMIUM || '/data/cache/bin/chromium', headless: HEADLESS, args: ['--no-sandbox'] });
  const results = [];
  const check = (name, cond) => results.push([name, !!cond]);
  try {
    const context = browser.contexts()[0] ?? (await browser.newContext());
    await context.newPage();
    await context.newPage();
    const keep = await context.newPage();
    const srv = await serve(path.join(__dirname, '..'));
    await keep.goto(srv.url + '/web/platform/index.html');
    const blankBefore = context.pages().filter((p) => p.url() === 'about:blank').length;
    const closed = await closeBlankPages(context);
    const left = context.pages().map((p) => p.url());
    check('the stale blank pages are closed', blankBefore >= 2 && closed === blankBefore);
    check('no blank page is left behind', left.every((u) => u !== 'about:blank'));
    check('the page with content is kept', left.some((u) => u.startsWith('http://127.0.0.1')));
  } finally {
    if (!process.env.CDP_URL) { await browser.close(); } else { for (const c of browser.contexts()) for (const p of c.pages()) if (p.url().startsWith('http://127.0.0.1')) await p.close(); }
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'BLANK_PAGES_PASS ' + results.length + '\n' : 'BLANK_PAGES_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('BLANK_PAGES_FAIL ' + e.stack + '\n'); process.exit(1); });
