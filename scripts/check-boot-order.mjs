#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const bootSource = fs.readFileSync(process.env.BOOT_SOURCE || path.join(root, 'web', 'wasm-boot.js'), 'utf8');
const dir = fs.mkdtempSync(path.join(root, 'target', 'boot-order-'));
fs.writeFileSync(path.join(dir, 'bevy-jayzee-wasm.js'), [
  'export default async function init() { globalThis.__stubInit = true; }',
  'export function start() { globalThis.__stubStarted = true; }',
].join('\n'));
fs.writeFileSync(path.join(dir, 'wasm-boot.js'), bootSource);
fs.copyFileSync(path.join(root, 'web', 'planet-host.mjs'), path.join(dir, 'planet-host.mjs'));
fs.copyFileSync(path.join(root, 'web', 'planet-load.mjs'), path.join(dir, 'planet-load.mjs'));
process.on('exit', () => fs.rmSync(dir, { recursive: true, force: true }));

const elements = new Map();
const element = (id) => {
  if (!elements.has(id)) {
    elements.set(id, { id, textContent: '', innerHTML: '', dataset: {}, style: {}, setAttribute(k, v) { this[k] = String(v); }, getAttribute() { return null; }, addEventListener() {}, classList: { add() {}, remove() {} } });
  }
  return elements.get(id);
};
const errors = [];
const window = globalThis;
window.window = globalThis;
window.location = { search: '', href: 'http://127.0.0.1/web/wasm-index.html' };
window.document = { getElementById: element, hidden: false, activeElement: { tagName: 'BODY' }, querySelectorAll: () => [], querySelector: () => null };
window.addEventListener = (type, fn) => { if (type === 'error' || type === 'unhandledrejection') errors.push(type); };
window.requestAnimationFrame = (cb) => setTimeout(() => cb(performance.now()), 16);
window.setInterval = globalThis.setInterval;
window.HTMLElement = class HTMLElement { focus() {} };
window.HTMLCanvasElement = class HTMLCanvasElement extends window.HTMLElement {};
window.PerformanceObserver = class PerformanceObserver { constructor(cb) { this.cb = cb; } observe() {} };
Object.defineProperty(globalThis, 'navigator', { value: { gpu: { requestAdapter: async () => ({ features: new Set(['timestamp-query']) }) } }, configurable: true, writable: true });
window.GPUAdapter = class GPUAdapter { requestDevice() { return Promise.resolve({}); } };
window.GPUDevice = class GPUDevice {};
window.GPUCommandEncoder = class GPUCommandEncoder {};
window.GPUCommandEncoder.prototype.finish = function () {};
for (const name of ['GPURenderPassEncoder', 'GPUComputePassEncoder', 'GPUCanvasContext', 'GPUBuffer', 'GPUTexture', 'GPUQueue']) window[name] = class { };
window.GPUBufferUsage = { COPY_SRC: 4, COPY_DST: 8, MAP_READ: 1 };
window.GPUMapMode = { READ: 1 };
Object.defineProperty(globalThis, 'fetch', { value: async () => ({ ok: true, json: async () => ({}) }), configurable: true, writable: true });

const timeout = setTimeout(() => {
  console.log('BOOT-ORDER-RESULT FAIL: the boot module did not finish within 15 s');
  process.exit(1);
}, 15000);
try {
  await import(pathToFileURL(path.join(dir, 'wasm-boot.js')).href);
} catch (error) {
  clearTimeout(timeout);
  console.log('BOOT-ORDER-RESULT FAIL: ' + String((error && error.stack) || error).split('\n').slice(0, 3).join(' | '));
  process.exit(1);
}
const failures = [];
const status = element('app-status');
const boot = element('boot-error');
if (boot.style.display === 'block') failures.push('boot error shown: ' + boot.textContent);
if (!String(status.textContent || '').length) failures.push('status text empty');
if (!globalThis.__stubInit) failures.push('wasm init never ran');
if (!globalThis.__stubStarted) failures.push('wasm start() never ran');
if (!window.__pipelineStats) failures.push('__pipelineStats missing after boot');
if (!window.__pipelineStats || !Array.isArray(window.__pipelineStats.builds)) failures.push('__pipelineStats.builds is not an array');
if (!Array.isArray(window.__bootMarks) || window.__bootMarks.length < 4) failures.push('boot marks missing: ' + JSON.stringify((window.__bootMarks || []).map((m) => m.label)));
clearTimeout(timeout);
console.log('BOOT-ORDER ' + JSON.stringify({ marks: (window.__bootMarks || []).map((m) => m.label), errorListeners: errors.length }));
if (failures.length) {
  console.log('BOOT-ORDER-RESULT FAIL: ' + failures.join('; '));
  process.exit(1);
}
console.log('BOOT-ORDER-RESULT PASS');
process.exit(0);
