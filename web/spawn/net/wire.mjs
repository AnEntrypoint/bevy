import { again } from '../device/again.mjs';

const BUNDLE = new URL('../../vendor/nostr-tools/nostr.bundle.js', import.meta.url).href;

const loadScript = (src) => new Promise((resolve, reject) => {
  const script = globalThis.document.createElement('script');
  script.src = src;
  script.onload = resolve;
  script.onerror = () => { script.remove(); reject(new TypeError(`Failed to fetch ${src}`)); };
  globalThis.document.head.append(script);
});

export const bringRelays = () => again(() => loadScript(BUNDLE), BUNDLE);

export async function openWire({ relay = null, room, namespace, displayName }) {
  if (typeof window.NostrTools?.generateSecretKey !== 'function') await bringRelays();
  const { WireweaveTransport } = await again(() => import('../../shell/net.mjs'), 'shell/net.mjs');
  const transport = new WireweaveTransport({ relay, room, namespace, displayName });
  await transport.connect();
  return transport;
}

export class LateWire {
  constructor(open) {
    this.wire = null;
    this.failure = null;
    this.left = false;
    this.open = open;
  }

  async start() {
    try {
      const wire = await this.open();
      if (this.left) wire.leave();
      else this.wire = wire;
    } catch (error) {
      this.failure = String(error?.message ?? error);
    }
    return this.wire !== null;
  }

  sendTo(peer, bytes) {
    return this.wire?.sendTo(peer, bytes) ?? false;
  }

  sendUnreliable(peer, bytes) {
    return this.wire?.sendUnreliable(peer, bytes) ?? false;
  }

  takeChanges() {
    return this.wire?.takeChanges() ?? [];
  }

  hostRanking() {
    return this.wire?.hostRanking?.() ?? [];
  }

  drain() {
    return this.wire?.drain() ?? [];
  }

  leave() {
    this.left = true;
    this.wire?.leave();
  }
}
