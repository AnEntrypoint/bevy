'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { HEADLESS } = require('./lib/browser-window.cjs');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { serve } = require('./static-serve.cjs');
const { CHROME_ARGS } = require('./kaggle/browser.cjs');

const USAGE = 'usage: spawn-compare.cjs <original address, or login:/@owner/world with SPAWN_TOKEN> <converted site folder> <out folder> [--wait=seconds] [--walk=seconds] [--only=original|converted]';
const VIEWPORT = { width: 960, height: 540 };
const SETTLE_MS = 6000;
const pause = (ms) => new Promise((done) => setTimeout(done, ms));

async function scroll(page, notches) {
  await page.mouse.move(VIEWPORT.width / 2, VIEWPORT.height / 2);
  for (let i = 0; i < Math.abs(notches); i += 1) { await page.mouse.wheel(0, 300 * Math.sign(notches)); await pause(150); }
}

async function drag(page, x, y) {
  await page.mouse.move(VIEWPORT.width / 2, VIEWPORT.height / 2);
  await page.mouse.down();
  for (let i = 1; i <= 20; i += 1) { await page.mouse.move(VIEWPORT.width / 2 + (x * i) / 20, VIEWPORT.height / 2 + (y * i) / 20); await pause(30); }
  await page.mouse.up();
}

async function walk(page, key, ms) {
  await page.keyboard.down(key);
  await pause(ms);
  await page.keyboard.up(key);
}

const VIEWS = [
  ['start', async () => {}],
  ['far', (page) => scroll(page, 10)],
  ['near', (page) => scroll(page, -30)],
  ['turned', async (page) => { await scroll(page, 6); await page.mouse.click(VIEWPORT.width / 2, VIEWPORT.height / 2); await pause(1500); await drag(page, 400, 0); }],
  ['walked', (page, walked) => walk(page, 'KeyW', walked)],
  ['down', (page) => drag(page, 0, 200)],
];

async function signedIn(address) {
  if (!address.startsWith('login:')) return address;
  if (!process.env.SPAWN_TOKEN) throw new Error('login: needs SPAWN_TOKEN');
  const origin = 'https://www.spawn.co';
  const answer = await fetch(origin + '/api/agent/v1/login-link', { method: 'POST', headers: { authorization: 'Bearer ' + process.env.SPAWN_TOKEN, 'content-type': 'application/json' }, body: JSON.stringify({ next: address.slice('login:'.length) }) });
  const body = await answer.json().catch(() => ({}));
  const link = Object.values(body).find((value) => typeof value === 'string' && /^(https:|\/)/.test(value));
  if (!answer.ok || !link) throw new Error('no login link: ' + answer.status);
  return new URL(link, origin).href;
}

async function look(name, address, out, wait, walked) {
  const profile = path.join(out, 'profile-' + name);
  fs.rmSync(profile, { recursive: true, force: true });
  const context = await chromium.launchPersistentContext(profile, { executablePath: process.env.GPU_CHROME_BIN || '/usr/bin/chromium', headless: HEADLESS, viewport: VIEWPORT, args: [...CHROME_ARGS, '--disable-blink-features=AutomationControlled', '--mute-audio', '--autoplay-policy=no-user-gesture-required'] });
  const said = [], shots = [];
  let lacking = '';
  try {
    const page = await context.newPage();
    page.on('console', (message) => { if (['error', 'warning'].includes(message.type())) said.push(message.type() + ' ' + message.text().slice(0, 600)); });
    page.on('pageerror', (error) => said.push('thrown ' + String(error.stack ?? error).slice(0, 600)));
    await page.goto(await signedIn(address), { waitUntil: 'domcontentloaded', timeout: 120000 });
    await pause(wait * 1000);
    said.push('adapter ' + await page.evaluate(async () => { const a = await navigator.gpu?.requestAdapter(); return a ? a.info.vendor + ' ' + a.info.architecture : 'none'; }));
    for (const [view, act] of VIEWS) {
      await act(page, walked);
      await pause(SETTLE_MS);
      const file = path.join(out, name + '-' + view + '.png');
      await page.screenshot({ path: file, timeout: 120000 });
      shots.push(file);
    }
    if (name === 'converted') lacking = await page.evaluate(() => document.getElementById('spawn-missing')?.textContent ?? '');
  } finally {
    fs.writeFileSync(path.join(out, name + '.log'), said.join('\n') + '\n');
    await context.close();
    fs.rmSync(profile, { recursive: true, force: true });
  }
  return lacking;
}

async function sheet(out) {
  const image = (file) => (fs.existsSync(file) ? '<img src="data:image/png;base64,' + fs.readFileSync(file).toString('base64') + '">' : '<p>none</p>');
  const rows = VIEWS.map(([view]) => '<h1>' + view + ': original | converted</h1><div>' + image(path.join(out, 'original-' + view + '.png')) + image(path.join(out, 'converted-' + view + '.png')) + '</div>');
  const browser = await chromium.launch({ executablePath: process.env.GPU_CHROME_BIN || '/usr/bin/chromium', headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 1288, height: 400 } });
    for (let part = 0; part * 3 < rows.length; part += 1) {
      await page.setContent('<style>body{margin:0;background:#222;color:#fff;font:14px sans-serif}h1{font-size:14px;margin:4px}div{display:flex;gap:8px}img{width:640px}</style>' + rows.slice(part * 3, part * 3 + 3).join(''), { waitUntil: 'load' });
      await page.screenshot({ path: path.join(out, 'sheet' + (part + 1) + '.png'), fullPage: true });
    }
  } finally { await browser.close(); }
}

async function main(args) {
  const [original, site, out, ...rest] = args;
  if (!original || !site || !out) throw new Error(USAGE);
  const options = Object.fromEntries(rest.map((word) => /^--(wait|walk|only)=(.+)$/.exec(word)?.slice(1) ?? (() => { throw new Error(word + ' is unknown. ' + USAGE); })()));
  const wait = Number(options.wait ?? 90), walked = Number(options.walk ?? 3) * 1000;
  fs.mkdirSync(out, { recursive: true });
  let lacking = '';
  if (options.only !== 'converted') await look('original', original, out, wait, walked);
  if (options.only !== 'original') {
    const files = await serve(path.resolve(site), { keepsSeconds: 600 });
    try { lacking = await look('converted', files.url + '/index.html', out, wait, walked); } finally { await files.close?.(); }
  }
  await sheet(out);
  console.log('RESULT ' + out);
  if (lacking) throw new Error('FAIL ' + lacking);
}

main(process.argv.slice(2)).then(() => process.exit(0), (error) => { console.error(String(error.stack ?? error)); process.exit(1); });
