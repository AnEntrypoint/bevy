import { parentPort, workerData } from "node:worker_threads";

const heard = new EventTarget();
Object.assign(globalThis, {
  self: globalThis, name: workerData.name, onmessage: null, close: () => parentPort.close(),
  postMessage: (data, hands) => parentPort.postMessage(data, hands?.transfer ?? hands),
  addEventListener: heard.addEventListener.bind(heard), removeEventListener: heard.removeEventListener.bind(heard),
});
await import(workerData.url);
parentPort.on("message", (data) => { const event = new MessageEvent("message", { data }); globalThis.onmessage?.(event); heard.dispatchEvent(event); });
