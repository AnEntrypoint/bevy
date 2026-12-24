const fs = require('fs');
const { CHROMIUM, HEADLESS } = require('./lib/browser-window.cjs');
const { chromium } = require('playwright-core');
const { CHROME_ARGS, EnvironmentFault, flat, mirrorFrames, openBrowser, watchPages } = require('./kaggle/browser.cjs');

const [probeFile, envText] = process.argv.slice(2);
const Probe = Object.getPrototypeOf(async function () {}).constructor;
const PAGE_TRIES = 2;
const IDLE_COPY_MS = 500;
const RESULT = 'RESULT ';

const launch = () => chromium.launch({ headless: HEADLESS, executablePath: process.env.CHROME_PATH || CHROMIUM || '/usr/bin/google-chrome', args: CHROME_ARGS });

const explained = (answer, why) => {
  if (!String(answer).startsWith(RESULT + '{')) return answer;
  const result = JSON.parse(answer.slice(RESULT.length));
  if (result.ready !== false && result.pass !== false && !result.panic) return answer;
  const { scenario, pass, failures, ...rest } = result;
  return RESULT + JSON.stringify({ scenario, pass, failures, why: why(), ...rest });
};

const draw = async (browser, adapter, source) => {
  const context = await browser.newContext({ viewport: { width: 960, height: 600 } });
  const pages = watchPages(context, adapter);
  if (/screenshot|drawImage/.test(source)) await mirrorFrames(context, { idleMs: source.includes('drawImage') ? IDLE_COPY_MS : 0 });
  const probe = new Probe('context', 'probeEnv', source)(context, JSON.parse(envText));
  probe.catch(() => null);
  try {
    return explained(await Promise.race([probe, pages.adapterLost]), pages.why);
  } catch (error) {
    if (error instanceof EnvironmentFault) throw error;
    await pages.look();
    throw new Error(flat(error && error.message || error, 400) + ' [' + pages.why() + ']');
  } finally {
    pages.stop();
  }
};

const main = async () => {
  if (probeFile === '--adapter') {
    const { browser, adapter } = await openBrowser(launch);
    await browser.close();
    return 'ADAPTER ' + JSON.stringify(adapter);
  }
  const source = fs.readFileSync(probeFile, 'utf8');
  for (let left = PAGE_TRIES - 1; ; left--) {
    const { browser, adapter } = await openBrowser(launch);
    try {
      return await draw(browser, adapter, source);
    } catch (error) {
      if (!(error instanceof EnvironmentFault) || left === 0) throw error;
    } finally {
      await browser.close().catch(() => null);
    }
  }
};

main().then((answer) => {
  console.log(answer);
  process.exitCode = 0;
}, (error) => {
  const environment = error instanceof EnvironmentFault;
  console.log((environment ? 'ENVIRONMENT ' : 'probe failed: ') + flat(error && error.message || error, 1300));
  process.exitCode = environment ? 4 : 1;
});
