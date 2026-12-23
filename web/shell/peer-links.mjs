const SIGNALS = 'data-signals-';
const PRESENCE = 'data-presence-';
const OFFER_WAIT_MS = 50000;
const OFFER_WAIT_DOUBLINGS = 1;
const ANSWER_WAIT_MS = 100000;

const markOf = (sdp) => /a=fingerprint:(\S+ \S+)/i.exec(sdp ?? '')?.[1] ?? null;

const contentOf = (event) => {
  try {
    return JSON.parse(event.content) ?? {};
  } catch {
    return {};
  }
};

export class PeerLinks {
  constructor(session) {
    this.session = session;
    this.offers = new WeakMap();
    this.answers = new WeakMap();
    this.tries = new Map();
    const make = session.createPeerConnection;
    session.createPeerConnection = (config) => {
      const pc = make(config);
      queueMicrotask(() => this.grantTime(pc));
      return pc;
    };
    session.addEventListener('peer-open', ({ detail }) => this.tries.delete(detail.peerPubkey));
    session.addEventListener('peer-error', ({ detail }) => {
      if (['answer', 'rollback'].includes(detail.stage)) this.answered(session.peers.get(detail.peerPubkey)?.pc);
    });
  }

  guard(subId, pass) {
    if (subId.startsWith(SIGNALS)) return (event) => this.signal(event, pass);
    if (subId.startsWith(PRESENCE)) return (event) => this.presence(event, pass);
    return pass;
  }

  presence(event, pass) {
    if (event.pubkey !== this.session.auth.pubkey && contentOf(event).action === 'join') this.session._closePeer(event.pubkey);
    pass(event);
  }

  signal(event, pass) {
    const { type, data } = contentOf(event);
    if (type === 'offer') this.offer(event, markOf(data?.sdp), pass);
    else if (type === 'answer') this.answer(event, markOf(data?.sdp), pass);
    else pass(event);
  }

  offer(event, mark, pass) {
    const known = this.offers.get(this.session.peers.get(event.pubkey)?.pc);
    if (known && known.mark !== mark) this.session._closePeer(event.pubkey);
    else if (known?.answering) return;
    pass(event);
    const pc = this.session.peers.get(event.pubkey)?.pc;
    if (!pc) return;
    if (!this.offers.has(pc)) {
      pc.addEventListener('signalingstatechange', () => {
        if (pc.signalingState === 'stable') this.answered(pc);
      });
    }
    this.offers.set(pc, { mark, answering: true });
  }

  answered(pc) {
    const known = this.offers.get(pc);
    if (known) known.answering = false;
  }

  answer(event, mark, pass) {
    const pc = this.session.peers.get(event.pubkey)?.pc;
    if (!pc) return;
    if (!this.answers.has(pc)) this.answers.set(pc, mark);
    if (this.answers.get(pc) === mark) {
      pass(event);
    } else if (pc.connectionState !== 'connected') {
      this.session._closePeer(event.pubkey);
      this.session._maybeConnect(event.pubkey);
    }
  }

  grantTime(pc) {
    const { session, tries } = this;
    const [key, peer] = [...session.peers].find(([, each]) => each.pc === pc) ?? [];
    if (!peer?.connectDeadline) return;
    const offers = session.auth.pubkey > key;
    const tried = tries.get(key) ?? 0;
    if (offers) tries.set(key, tried + 1);
    clearTimeout(peer.connectDeadline);
    peer.connectDeadline = setTimeout(() => {
      if (session.peers.get(key) !== peer || pc.connectionState === 'connected') return;
      session._closePeer(key);
      session._scheduleReconnect(key, peer.failCount);
    }, offers ? OFFER_WAIT_MS * 2 ** Math.min(tried, OFFER_WAIT_DOUBLINGS) : ANSWER_WAIT_MS);
  }
}
