const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window);
const pending = new Map();
const simulateHidden = new URLSearchParams(location.search).has('hidden-sim');
let nextId = 1;
let backgroundTick = () => {};

const isHidden = () => simulateHidden || document.hidden;
const stubHidden = !new URLSearchParams(location.search).has('nostub');

function fire(id, time) {
  const callback = pending.get(id);
  if (!callback) return;
  pending.delete(id);
  callback(time);
}

window.requestAnimationFrame = (callback) => {
  const id = nextId;
  nextId += 1;
  pending.set(id, callback);
  nativeRequestAnimationFrame((time) => {
    if (!simulateHidden) fire(id, time);
  });
  return id;
};

window.cancelAnimationFrame = (id) => {
  pending.delete(id);
};

export function setBackgroundTick(fn) {
  backgroundTick = fn;
}

const canvasConfig = new WeakMap();
const configureCanvas = GPUCanvasContext.prototype.configure;
GPUCanvasContext.prototype.configure = function configure(config) {
  canvasConfig.set(this, config);
  return configureCanvas.call(this, config);
};
const currentCanvasTexture = GPUCanvasContext.prototype.getCurrentTexture;
GPUCanvasContext.prototype.getCurrentTexture = function getCurrentTexture() {
  const config = canvasConfig.get(this);
  if (!stubHidden || !isHidden() || !config) return currentCanvasTexture.call(this);
  const { width, height } = this.canvas;
  if (!this.hiddenTexture || this.hiddenTexture.width !== width || this.hiddenTexture.height !== height) {
    if (this.hiddenTexture) this.hiddenTexture.texture.destroy();
    const texture = config.device.createTexture({ size: [width, height], format: config.format, usage: config.usage ?? GPUTextureUsage.RENDER_ATTACHMENT });
    this.hiddenTexture = { texture, width, height };
  }
  return this.hiddenTexture.texture;
};

const clock = new Worker(URL.createObjectURL(new Blob(['setInterval(() => postMessage(0), 16);'], { type: 'text/javascript' })));
const MIN_BACKGROUND_INTERVAL_MS = 12;
let lastBackgroundFrame = 0;
clock.onmessage = () => {
  const now = performance.now();
  if (!isHidden() || now - lastBackgroundFrame < MIN_BACKGROUND_INTERVAL_MS) return;
  lastBackgroundFrame = now;
  for (const id of [...pending.keys()]) fire(id, now);
  backgroundTick();
};
