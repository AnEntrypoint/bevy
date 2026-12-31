const PACKED = /\.(m?js|wasm)$/;
const kept = () => "spawn-code:" + self.registration.scope;

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));
self.addEventListener("message", (event) => { if (event.data === "claim") event.waitUntil(self.clients.claim()); });
self.addEventListener("fetch", (event) => {
  const { request } = event, url = new URL(request.url);
  if (request.method !== "GET" || !url.href.startsWith(self.registration.scope) || !PACKED.test(url.pathname)) return;
  event.respondWith(caches.match(request, { cacheName: kept(), ignoreSearch: true }).then((hit) => hit ?? fetch(request), () => fetch(request)));
});
