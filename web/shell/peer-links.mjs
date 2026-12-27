const markOf = (sdp) => ['fingerprint:\\S+ \\S+', 'ice-ufrag:\\S+'].map((line) => new RegExp('a=(' + line + ')', 'i').exec(sdp ?? '')?.[1]).join(' ');

export function answerOnce(session) {
  const answering = new WeakMap();
  const watched = new WeakSet();
  const apply = session._applySignal.bind(session);
  const done = (pc) => answering.delete(pc);
  session._applySignal = (from, data) => {
    if (data.type !== 'offer') return apply(from, data);
    const mark = markOf(data.data?.sdp);
    const before = session.peers.get(from)?.pc;
    if (before && answering.get(before) === mark) return undefined;
    const result = apply(from, data);
    const pc = session.peers.get(from)?.pc;
    if (!pc) return result;
    if (!watched.has(pc)) {
      watched.add(pc);
      pc.addEventListener('signalingstatechange', () => {
        if (pc.signalingState === 'stable') done(pc);
      });
    }
    answering.set(pc, mark);
    return result;
  };
  session.addEventListener('peer-error', ({ detail }) => {
    if (['answer', 'rollback'].includes(detail.stage)) done(session.peers.get(detail.peerPubkey)?.pc);
  });
}
