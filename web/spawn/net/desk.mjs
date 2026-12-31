import { offerParty } from './party.mjs';

const COPIED = 'The invite link is copied. Send it to a friend.';

async function give(link, { toast, title }) {
  const { navigator } = globalThis;
  if (navigator.share && globalThis.matchMedia?.('(pointer: coarse)').matches) {
    try {
      await navigator.share({ title, url: link });
      return;
    } catch (error) {
      if (error.name === 'AbortError') return;
    }
  }
  try {
    await navigator.clipboard.writeText(link);
    toast(COPIED);
  } catch {
    toast(`Send this address to a friend: ${link}`, 30);
  }
}

export function offer(net, { own, heard, menu, opens, toast, page = {}, title = '', on }) {
  const invite = () => give(net.invite(), { toast, title });
  opens.set('spawn:invite', invite);
  opens.set('spawn:share', invite);
  menu.add('Invite a friend', invite);
  offerParty(net, { menu, opens, toast, heard: net.onAsked });
  heard(() => net.profile({ name: own.name, guest: own.guest, person: own.person }));
  page.invited = null;
  globalThis.addEventListener?.('pageshow', (event) => { if (event.persisted) globalThis.location.reload(); });
  const told = new Map();
  const seen = () => {
    const here = new Map(net.players.here().map((player) => [player.number, player.name]));
    page.online = here.size > 1;
    for (const [number, name] of here) if (number !== net.me && !told.has(number)) toast(`${name || 'A player'} is here.`);
    for (const [number, name] of told) if (number !== net.me && !here.has(number)) toast(`${name || 'A player'} has left.`);
    told.clear();
    for (const [number, name] of here) told.set(number, name);
  };
  on('who', seen);
  on('joined', seen);
  on('otherbuild', () => toast('Someone here runs another version of this game. Reload the page to play together.', 15));
}
