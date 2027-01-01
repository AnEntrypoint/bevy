import { onceEach } from "./once.mjs";
import { asOneSite } from "./one-site.mjs";
import { unmixed } from "./unmixed.mjs";

export function rewrite(text) {
  const once = onceEach(text), wgsl = asOneSite(once);
  return { once, wgsl, clean: unmixed(wgsl) };
}
if (typeof WorkerGlobalScope !== "undefined" && globalThis instanceof WorkerGlobalScope) {
  globalThis.onmessage = ({ data: { id, text } }) => {
    try {
      const { once, wgsl, clean } = rewrite(text);
      postMessage({ id, once: once === text ? null : once, wgsl: wgsl === once ? null : wgsl, clean: clean === wgsl ? null : clean });
    } catch (error) { postMessage({ id, fault: String(error?.message ?? error) }); }
  };
}
