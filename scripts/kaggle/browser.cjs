'use strict';

const CHROME_ARGS = ['--no-sandbox', '--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan', '--disable-vulkan-surface', '--ignore-gpu-blocklist'];
const ADAPTER_PAGE = 'http://localhost/adapter';
const NO_ADAPTER = 'no WebGPU adapter';
const ADAPTER_WITHIN_MS = 60000;
const ASK_MS = 20000;
const ANSWER_MS = 5000;
const FRAME_MS = 5000;
const FIRST_PAUSE_MS = 500;
const LONGEST_PAUSE_MS = 4000;
const LAUNCHES = 2;
const CONSOLE_LINES = 6;
const PROBLEM_LINES = 4;
const LINE_CHARS = 180;
const WHY_CHARS = 1100;
const SOFTWARE = /swiftshader|llvmpipe|lavapipe/i;
const OPTIONAL_FILE = /\/(status\.json|favicon\.\w+)(\?|$)/;

class EnvironmentFault extends Error {}

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const flat = (text, limit) => String(text).replace(/\s+/g, ' ').replace(/[{}]/g, (brace) => (brace === '{' ? '(' : ')')).replace(/\b(PASS|FAIL)\b/g, (word) => word.toLowerCase()).trim().slice(0, limit);
const bounded = (work, ms, what) => {
  let timer;
  const late = new Promise((_, refuse) => { timer = setTimeout(() => refuse(new Error(what + ' took over ' + ms / 1000 + ' s')), ms); });
  return Promise.race([work, late]).finally(() => clearTimeout(timer));
};

const requestAdapter = async (browser) => {
  const context = await browser.newContext();
  try {
    const page = await context.newPage();
    await page.route('**/*', (route) => route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>adapter</title>' }));
    await page.goto(ADAPTER_PAGE, { timeout: ASK_MS });
    return await page.evaluate(async () => {
      if (!navigator.gpu) return { missing: 'the browser has no navigator.gpu' };
      const adapter = await navigator.gpu.requestAdapter();
      if (!adapter) return { missing: 'requestAdapter gives null' };
      const { vendor, architecture, description, isFallbackAdapter } = adapter.info;
      return { name: [vendor, architecture, description].filter(Boolean).join(' ') || 'unnamed', software: Boolean(isFallbackAdapter) };
    });
  } finally {
    await context.close().catch(() => null);
  }
};

const gpuState = async (browser) => {
  const session = await browser.newBrowserCDPSession();
  const { gpu } = await session.send('SystemInfo.getInfo');
  await session.detach().catch(() => null);
  const devices = gpu.devices.map((device) => [device.vendorString || device.vendorId, device.deviceString || device.deviceId, device.driverVersion].filter(Boolean).join(' '));
  const features = ['webgpu', 'vulkan', 'gpu_compositing'].map((name) => name + '=' + (gpu.featureStatus?.[name] ?? 'unknown'));
  return 'devices ' + (devices.join(', ') || 'none') + '; ' + features.join(' ');
};

const waitForAdapter = async (browser, { withinMs = ADAPTER_WITHIN_MS, software = false, ask = requestAdapter, rest = pause, state = gpuState } = {}) => {
  const began = Date.now();
  let last = 'never asked';
  for (let attempts = 1, wait = FIRST_PAUSE_MS; attempts === 1 || Date.now() - began < withinMs; attempts++, wait = Math.min(LONGEST_PAUSE_MS, wait * 2)) {
    const answer = await bounded(ask(browser), ASK_MS, 'the adapter request').catch((error) => ({ missing: error.message }));
    if (answer.name && (software || (!answer.software && !SOFTWARE.test(answer.name)))) return { name: answer.name, attempts, ms: Date.now() - began };
    last = answer.missing || 'only the software adapter ' + answer.name;
    await rest(wait);
  }
  const seen = await bounded(state(browser), ANSWER_MS, 'reading the GPU state').catch((error) => error.message);
  throw new EnvironmentFault(NO_ADAPTER + ' within ' + Math.round((Date.now() - began) / 1000) + ' s: ' + last + '; ' + seen);
};

const openBrowser = async (launch, options) => {
  let fault;
  for (let launches = 0; launches < LAUNCHES; launches++) {
    let browser;
    try {
      browser = await launch();
      return { browser, adapter: await waitForAdapter(browser, options) };
    } catch (error) {
      fault = error instanceof EnvironmentFault ? error : new EnvironmentFault('the browser did not start: ' + error.message);
      if (browser) await browser.close().catch(() => null);
    }
  }
  throw fault;
};

const onNewPage = (context, prepare) => {
  const newPage = context.newPage.bind(context);
  context.newPage = async () => {
    const page = await newPage();
    await prepare(page);
    return page;
  };
};

const readState = (page) => bounded(page.evaluate(() => {
  const status = document.getElementById('app-status');
  return { ready: status?.dataset.appReady === 'true', blocker: status?.dataset.blocker || null, detail: document.getElementById('boot-error')?.textContent || null, status: status?.textContent || null, panic: window.__bevyPanic || null };
}), ANSWER_MS, 'reading the page');

const watchPages = (context, adapter) => {
  const seen = { console: [], errors: [], http: [], state: null };
  const open = new Set();
  const keep = (list, text, limit) => {
    list.push(flat(text, LINE_CHARS));
    if (list.length > limit) list.shift();
  };
  const look = async () => {
    for (const page of open) seen.state = await readState(page).catch((error) => ({ silent: error.message }));
  };
  onNewPage(context, (page) => {
    open.add(page);
    page.on('console', (message) => keep(seen.console, message.type() + ': ' + message.text(), CONSOLE_LINES));
    page.on('pageerror', (error) => keep(seen.errors, error.message, PROBLEM_LINES));
    page.on('crash', () => keep(seen.errors, 'the page crashed', PROBLEM_LINES));
    page.on('response', (response) => { if (response.status() >= 400 && !OPTIONAL_FILE.test(response.url())) keep(seen.http, response.status() + ' ' + response.url(), PROBLEM_LINES); });
    page.on('requestfailed', (request) => {
      const reason = request.failure()?.errorText || 'failed';
      if (reason !== 'net::ERR_ABORTED') keep(seen.http, reason + ' ' + request.url(), PROBLEM_LINES);
    });
    const close = page.close.bind(page);
    page.close = async (...options) => {
      if (open.has(page)) await look();
      open.delete(page);
      return close(...options);
    };
  });
  const why = () => {
    const { state } = seen;
    const parts = [];
    if (state?.silent) parts.push('the page gave no answer: ' + state.silent);
    if (state?.blocker) parts.push('blocker ' + flat(state.detail || state.blocker, LINE_CHARS));
    if (state?.panic) parts.push('panic ' + flat(state.panic, LINE_CHARS));
    if (state && !state.silent && !state.blocker) parts.push('no blocker, status ' + flat(state.status || 'empty', LINE_CHARS));
    parts.push('adapter ' + adapter.name + ' after ' + adapter.attempts + ' requests');
    if (seen.http.length) parts.push('http ' + seen.http.join(' , '));
    if (seen.errors.length) parts.push('errors ' + seen.errors.join(' , '));
    if (seen.console.length) parts.push('console ' + seen.console.join(' , '));
    return flat(parts.join('; '), WHY_CHARS);
  };
  let watching = true;
  const adapterLost = (async () => {
    while (watching) {
      await pause(1000);
      for (const page of open) {
        const state = await readState(page).catch(() => null);
        if (watching && state?.blocker === NO_ADAPTER) {
          seen.state = state;
          throw new EnvironmentFault('the page got ' + NO_ADAPTER + ' although the browser had one; ' + why());
        }
      }
    }
    return new Promise(() => {});
  })();
  adapterLost.catch(() => null);
  return { look, why, adapterLost, stop: () => { watching = false; } };
};

const mirrorInPage = ({ idleMs, frameMs }) => {
  if (typeof GPUCanvasContext === 'undefined') return;
  const IN_FLIGHT = 4;
  const DRAWN_MS = 2000;
  const { configure, getCurrentTexture } = GPUCanvasContext.prototype;
  const { createCommandEncoder, createBuffer } = GPUDevice.prototype;
  const { copyTextureToBuffer, finish } = GPUCommandEncoder.prototype;
  const { submit } = GPUQueue.prototype;
  const surfaces = new WeakMap();
  const swizzled = { rgba8unorm: false, bgra8unorm: true };

  const paint = (surface, pixels, width, height, stride) => {
    const image = new ImageData(width, height);
    const to = new Uint32Array(image.data.buffer);
    const swap = swizzled[surface.format];
    for (let y = 0; y < height; y++) {
      const row = y * stride;
      for (let x = 0; x < width; x++) {
        const value = pixels[row + x];
        to[y * width + x] = 0xff000000 | (swap ? (value & 0xff00) | ((value & 0xff) << 16) | ((value >>> 16) & 0xff) : value);
      }
    }
    if (!surface.frame || surface.frame.width !== width || surface.frame.height !== height) {
      surface.frame = new OffscreenCanvas(width, height);
      surface.brush = surface.frame.getContext('2d', { willReadFrequently: true });
    }
    surface.brush.putImageData(image, 0, 0);
  };

  const copy = async (surface, texture, waiting) => {
    const { device } = surface;
    const { width, height } = texture;
    const bytesPerRow = Math.ceil(width * 4 / 256) * 256;
    const size = bytesPerRow * height;
    const order = ++surface.copies;
    let buffer = null;
    surface.inFlight += 1;
    try {
      if (!(surface.format in swizzled)) throw new Error('a canvas of format ' + surface.format + ' cannot be read');
      const spare = surface.free.findIndex((entry) => entry.device === device && entry.buffer.size === size);
      buffer = spare >= 0 ? surface.free.splice(spare, 1)[0].buffer : null;
      for (const entry of surface.free.splice(spare >= 0 ? surface.free.length : 0)) entry.buffer.destroy();
      device.pushErrorScope('validation');
      buffer ||= createBuffer.call(device, { size, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ });
      const encoder = createCommandEncoder.call(device);
      copyTextureToBuffer.call(encoder, { texture }, { buffer, bytesPerRow }, [width, height]);
      submit.call(device.queue, [finish.call(encoder)]);
      const [refused] = await Promise.all([device.popErrorScope(), buffer.mapAsync(GPUMapMode.READ)]);
      if (refused) throw new Error(refused.message);
      if (order > surface.shown) {
        paint(surface, new Uint32Array(buffer.getMappedRange()), width, height, bytesPerRow / 4);
        surface.shown = order;
      }
      buffer.unmap();
      surface.free.push({ device, buffer });
      surface.error = null;
      waiting.forEach((done) => done(true));
    } catch (error) {
      if (buffer) buffer.destroy();
      surface.error = String(error && error.message || error);
      waiting.forEach((done) => done(false));
    } finally {
      surface.inFlight -= 1;
    }
  };

  GPUCanvasContext.prototype.configure = function (configuration) {
    const surface = surfaces.get(this.canvas) || { frame: null, brush: null, free: [], waiting: [], inFlight: 0, copies: 0, shown: 0, queued: false, copiedAt: -Infinity, drawnAt: -Infinity, error: null };
    surface.device = configuration.device;
    surface.format = configuration.format;
    surfaces.set(this.canvas, surface);
    return configure.call(this, { ...configuration, usage: (configuration.usage ?? GPUTextureUsage.RENDER_ATTACHMENT) | GPUTextureUsage.COPY_SRC });
  };

  GPUCanvasContext.prototype.getCurrentTexture = function () {
    const texture = getCurrentTexture.call(this);
    const surface = surfaces.get(this.canvas);
    const now = performance.now();
    const wanted = surface && (surface.waiting.length > 0 || now - surface.drawnAt < DRAWN_MS || (idleMs > 0 && now - surface.copiedAt >= idleMs));
    if (wanted && !surface.queued && surface.inFlight < IN_FLIGHT) {
      surface.queued = true;
      surface.copiedAt = now;
      const waiting = surface.waiting.splice(0);
      queueMicrotask(() => {
        surface.queued = false;
        copy(surface, texture, waiting);
      });
    }
    return texture;
  };

  for (const type of [CanvasRenderingContext2D, OffscreenCanvasRenderingContext2D]) {
    const { drawImage } = type.prototype;
    type.prototype.drawImage = function (source, ...place) {
      const surface = surfaces.get(source);
      if (surface) surface.drawnAt = performance.now();
      return drawImage.call(this, surface?.frame || source, ...place);
    };
  }

  let shown = null;
  const hide = () => {
    if (!shown) return;
    shown.remove();
    URL.revokeObjectURL(shown.src);
    shown = null;
  };
  const show = async () => {
    hide();
    const canvas = [...document.querySelectorAll('canvas')].find((entry) => surfaces.has(entry));
    if (!canvas) return;
    const surface = surfaces.get(canvas);
    const drawn = await Promise.race([new Promise((done) => surface.waiting.push(done)), new Promise((done) => setTimeout(done, frameMs, false))]);
    if (!drawn) {
      console.error('[frame-mirror] the canvas gave no frame: ' + (surface.error || 'nothing was presented in ' + frameMs / 1000 + ' s'));
      return;
    }
    const picture = new Image();
    picture.src = URL.createObjectURL(await surface.frame.convertToBlob({ type: 'image/png' }));
    await picture.decode();
    const box = canvas.getBoundingClientRect();
    const { zIndex, borderRadius } = getComputedStyle(canvas);
    Object.assign(picture.style, { position: 'absolute', left: canvas.offsetLeft + 'px', top: canvas.offsetTop + 'px', width: box.width + 'px', height: box.height + 'px', maxWidth: 'none', maxHeight: 'none', margin: '0', padding: '0', border: '0', borderRadius, zIndex, pointerEvents: 'none' });
    canvas.after(picture);
    shown = picture;
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  };
  window.__frameMirror = { show, hide };
};

const mirrorFrames = async (context, { idleMs = 0, frameMs = FRAME_MS } = {}) => {
  await context.addInitScript(mirrorInPage, { idleMs, frameMs });
  onNewPage(context, (page) => {
    const screenshot = page.screenshot.bind(page);
    page.screenshot = async (options) => {
      await page.evaluate(() => window.__frameMirror?.show());
      try {
        return await screenshot(options);
      } finally {
        await page.evaluate(() => window.__frameMirror?.hide()).catch(() => null);
      }
    };
  });
};

const main = async () => {
  const { chromium } = require('playwright-core');
  const browser = await chromium.connectOverCDP('http://127.0.0.1:' + Number(process.argv[2]));
  console.log('ADAPTER ' + JSON.stringify(await waitForAdapter(browser)));
};

module.exports = { CHROME_ARGS, NO_ADAPTER, EnvironmentFault, bounded, flat, mirrorFrames, openBrowser, waitForAdapter, watchPages };

if (require.main === module) {
  main().then(() => process.exit(0), (error) => {
    console.log('ENVIRONMENT ' + flat(error.message || error, WHY_CHARS));
    process.exit(4);
  });
}
