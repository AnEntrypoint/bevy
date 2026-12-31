const NO_CHANNEL = 'general';
const NOTES_KEPT = 50;
const CHANNELS_KEPT = 8;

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

export function makeChat({ session, players, shelf, clock }) {
  let channels = { [NO_CHANNEL]: true };
  const saidAt = new Map();
  const seen = new Set();
  const stored = shelf?.read('notes');
  let notes = Array.isArray(stored) ? stored : [];
  const ruleOf = (name) => {
    const rule = channels[name];
    return rule === false ? { post: false } : typeof rule === 'object' ? rule : {};
  };
  const refuses = (by, channel) => {
    const rule = ruleOf(channel);
    if (rule.post === false) return 'this channel is only read';
    const left = (saidAt.get(`${by} ${channel}`) ?? -Infinity) + (Number(rule.slow) || 0) * 1000 - clock();
    return left > 0 ? `wait ${Math.ceil(left / 1000)} s before you say more` : null;
  };
  const spoke = (by, channel) => saidAt.set(`${by} ${channel}`, clock());
  const keep = (told) => {
    seen.add(told.id);
    if (ruleOf(told.channel).waits !== true) return;
    notes.push(told);
    const own = notes.filter((note) => note.channel === told.channel);
    if (own.length > NOTES_KEPT) notes.splice(notes.indexOf(own[0]), 1);
    const names = [...new Set(notes.map((note) => note.channel).reverse())].slice(0, CHANNELS_KEPT);
    notes = notes.filter((note) => names.includes(note.channel));
    shelf?.write('notes', notes);
  };
  return {
    get channels() { return channels; },
    set channels(next) {
      for (const [name, rule] of Object.entries(next ?? {})) {
        if (typeof rule !== 'boolean' && (typeof rule !== 'object' || rule === null)) throw new Error(`chat.channels.${name}: say true, false or { post, slow, waits }`);
      }
      channels = next ?? {};
    },
    async say(text, channel = NO_CHANNEL) {
      const words = String(text).trim();
      if (words === '') return 'there is nothing to say';
      const by = session().number;
      const why = refuses(by, channel);
      if (why !== null) return why;
      spoke(by, channel);
      session().say({ k: 'chat', text: words.slice(0, 500), channel });
      return null;
    },
    tell(text, channel = NO_CHANNEL) {
      const words = String(text).trim();
      if (words === '') return 'there is nothing to say';
      session().say({ k: 'chat', world: true, text: words.slice(0, 500), channel });
      return null;
    },
    admits(by, channel) {
      if (refuses(by, channel) !== null) return false;
      spoke(by, channel);
      return true;
    },
    keep,
    learn(told) {
      if (seen.has(told.id)) return null;
      keep(told);
      return this.line(told, false);
    },
    kept: () => [...notes],
    recall() {
      return notes.map((told) => {
        seen.add(told.id);
        return this.line(told, false);
      });
    },
    line(told, now = true) {
      const by = players.at(told.by);
      return { id: told.id, by, name: by?.name || told.name || '', text: told.text, time: told.time, channel: told.channel, now };
    },
  };
}
