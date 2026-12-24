const NO_CHANNEL = 'general';

export function makeRoom({ session, go, memory, isBuild }) {
  let solo = false;
  let slot = 0;
  let named = '';
  return {
    get name() { return named; },
    begin(name) { named = name; },
    build: isBuild,
    get maxPlayers() { return session().maxPlayers; },
    set maxPlayers(most) {
      const next = Math.max(0, Math.floor(Number(most) || 0));
      if (next === session().maxPlayers) return;
      session().maxPlayers = next;
      session().share('room.maxPlayers', next);
    },
    get solo() { return solo; },
    set solo(alone) {
      solo = Boolean(alone);
      if (solo) go.alone();
    },
    get slot() { return slot; },
    set slot(next) {
      slot = next;
      go.slot(next);
    },
    get spectating() { return session().spectating; },
    set spectating(watches) { go.spectate(Boolean(watches)); },
    get spectators() { return go.spectators(); },
    count: (group, most = Infinity) => Math.min(most, memory.count?.(group, most) ?? 0),
    hear: async (groups) => {
      if (!Array.isArray(groups) || groups.some((group) => !Number.isInteger(group))) throw new Error('room.hear takes the list of the groups this device asks for, whole numbers');
      return 0;
    },
    join: (name) => go.to(String(name)),
    rejoin: () => go.again(),
    remove: (player) => { if (player) session().remove(player.number); },
    reset: () => session().reset(go.now()),
  };
}

export function makeChat({ session, players }) {
  let channels = { [NO_CHANNEL]: true };
  return {
    get channels() { return channels; },
    set channels(next) {
      for (const [name, rule] of Object.entries(next ?? {})) {
        if (typeof rule !== 'boolean') throw new Error(`chat.channels.${name}: post, slow and waits are kept by Spawn's server, which this copy of the game runs without. Say true or false`);
      }
      channels = next ?? {};
    },
    async say(text, channel = NO_CHANNEL) {
      const words = String(text).trim();
      if (words === '') return 'there is nothing to say';
      const rule = channels[channel];
      if (rule === false) return 'this channel is only read';
      session().say({ k: 'chat', text: words.slice(0, 500), channel });
      return null;
    },
    tell(text, channel = NO_CHANNEL) {
      const words = String(text).trim();
      if (words === '') return 'there is nothing to say';
      session().say({ k: 'chat', world: true, text: words.slice(0, 500), channel });
      return null;
    },
    line(told) {
      const by = players.at(told.by);
      return { id: told.id, by, name: by?.name ?? '', text: told.text, time: told.time, channel: told.channel, now: true };
    },
  };
}
