'use strict';

const REFUSED = /^error WebSocket connection to '(wss?:\/\/[^']+)' failed/;
const nameOf = (address) => new URL(address).href;

function watchRelays(page) {
  const asked = new Set(), answered = new Set();
  page.on('websocket', (socket) => {
    const relay = nameOf(socket.url());
    asked.add(relay);
    socket.on('framereceived', () => answered.add(relay));
  });
  return { asked, answered };
}

function judgeRelays(faults, { asked, answered }) {
  const isHeard = answered.size > 0;
  const passedOver = (said) => isHeard && REFUSED.test(said);
  const silent = asked.size > 0 && !isHeard ? ['no relay answered: ' + [...asked].join(' ')] : [];
  return { faults: [...faults.filter((said) => !passedOver(said)), ...silent], warnings: faults.filter(passedOver) };
}

module.exports = { judgeRelays, watchRelays };
