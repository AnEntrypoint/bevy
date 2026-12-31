export const partyOf = (player, shared, players) => {
  const id = shared.get(`party:${player.number}`);
  if (!id) return null;
  const members = players.here().filter((other) => shared.get(`party:${other.number}`) === id);
  if (members.length < 2 || !members.includes(player)) return null;
  return { id, leader: members.find((member) => member.id === id) ?? members[0], size: members.length };
};

export function offerParty(net, { menu, opens, toast, heard }) {
  const { session, players } = net;
  const asking = new Set();
  const lead = (number) => session.shared.get(`party:${number}`);
  const join = (from) => {
    const its = players.at(from);
    const id = lead(from) || its.id;
    net.share(`party:${net.me}`, id);
    if (!lead(from)) net.share(`party:${from}`, id);
    toast(`You are in ${its.name || 'their'}'s party.`);
  };
  opens.set('spawn:party', (rest) => {
    const [act, id] = String(rest).split('/');
    if (act === 'leave') net.share(`party:${net.me}`, '');
    else if (act === 'add') {
      const to = players.here().find((player) => player.id === id && player.number !== net.me);
      if (!to) return toast('That player is not in this room.');
      session.say({ k: 'ask', to: to.number });
      toast(`${to.name || 'They'} can join your party from the menu.`);
    }
    return undefined;
  });
  heard(({ to, by }) => {
    if (to !== net.me || by === net.me) return;
    const name = players.at(by)?.name || 'A player';
    toast(`${name} asks you into a party. Open the menu to join.`);
    if (asking.has(by)) return;
    asking.add(by);
    menu.add(`Join ${name}'s party`, () => join(by));
  });
}
