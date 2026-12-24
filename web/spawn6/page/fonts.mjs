import { bringsBlob } from '../../spawn/device/lasting.mjs';

const PIXEL = { 'Geist Pixel': 'Square', 'Geist Pixel Square': 'Square', 'Geist Pixel Grid': 'Grid', 'Geist Pixel Circle': 'Circle', 'Geist Pixel Triangle': 'Triangle', 'Geist Pixel Line': 'Line' };
export const FALLBACK = 'ui-monospace, Menlo, Consolas, monospace';
const address = (shape) => new URL(`./fonts/GeistPixel-${shape}.woff2`, import.meta.url).href;
export const faces = () => Object.entries(PIXEL).map(([name, shape]) => `@font-face{font-family:'${name}';src:url('${address(shape)}') format('woff2');font-display:swap}`).join('\n');
const safe = (name) => name.replace(/["'\\;{}<>]/g, '');
export const familyOf = (name) => (name ? `'${safe(String(name))}', ${FALLBACK}` : `system-ui, sans-serif`);
export const isHeld = (name) => name === undefined || name === null || PIXEL[name] !== undefined;

const inlined = new Map();
export function inlineFace(name) {
  const shape = PIXEL[name];
  if (shape === undefined) return Promise.resolve('');
  if (!inlined.has(shape)) inlined.set(shape, bringsBlob(address(shape)).then(({ blob }) => blob ?? Promise.reject(new Error('the font is not on the site'))).then(dataOf));
  return inlined.get(shape).then((url) => `@font-face{font-family:'${name}';src:url('${url}') format('woff2')}`, () => { inlined.delete(shape); return ''; });
}
export const dataOf = (blob) => new Promise((done, fails) => { const reader = new FileReader(); reader.onload = () => done(reader.result); reader.onerror = () => fails(reader.error); reader.readAsDataURL(blob); });
export const names = Object.keys(PIXEL);
