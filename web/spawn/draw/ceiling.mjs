import { loading } from "../device/shell.mjs";

export const CEILING = 3 * 2 ** 30;

const texelBytes = (format) => /^bc[14]/.test(format) ? 0.5 : /^bc|^astc-4x4/.test(format) ? 1 : /rgba32/.test(format) ? 16 : /rgba16|rg32|stencil8$/.test(format) ? 8 : /^r8/.test(format) ? 1 : /^rg8|^r16|depth16/.test(format) ? 2 : 4;
export function bytesOfTexture({ size, format, mipLevelCount = 1, sampleCount = 1 }) {
  const wide = size.width ?? size[0], high = size.height ?? size[1] ?? 1, deep = size.depthOrArrayLayers ?? size[2] ?? 1;
  let sum = 0; for (let mip = 0; mip < mipLevelCount; mip++) sum += Math.max(1, wide >> mip) * Math.max(1, high >> mip);
  return sum * deep * sampleCount * texelBytes(format);
}

export function ceils(device, limit = CEILING) {
  let live = 0, peak = 0, isStopped = false;
  for (const [name, sizeOf] of [["createTexture", bytesOfTexture], ["createBuffer", (wanted) => wanted.size]]) {
    const make = device[name]; if (!make) continue;
    device[name] = function (wanted) {
      const bytes = sizeOf(wanted);
      if (!isStopped && live + bytes > limit) {
        isStopped = true; device.destroy();
        console.error("the page asked for over " + Math.round(limit / 2 ** 20) + " MB of graphics memory and was stopped");
        loading.fail("This game asked for more graphics memory than a page may take.", "Nothing else in the browser is affected.");
      }
      const made = make.call(this, wanted), destroy = made?.destroy; if (!destroy) return made;
      let isHeld = true; live += bytes;
      if (live > peak) globalThis.spawnGraphicsPeak = peak = live;
      made.destroy = function () { if (isHeld) { isHeld = false; live -= bytes; } return destroy.call(this); };
      return made;
    };
  }
}
