import { Refusal } from "../../spawn/core/refusal.mjs";

const PARTY = "~party", GUILD = "~guild", MAIL = "~mail", NOTE = "~note", LETTERS = 100, RANKS = ["member", "officer", "leader"], NOBODY = Object.freeze([]);
export const SOCIAL = new Set([PARTY, GUILD, MAIL, NOTE]);
const rankOf = (guild) => RANKS.indexOf(guild?.rank);
const nameOf = (row) => row.data.displayName ?? row.account?.displayName ?? row.name;

export class Social {
  constructor(world, once) {
    this.world = world;
    this.once = once;
    this.asks = new Set();
    this.asked = new Set();
    this.joining = null;
    this.letters = null;
  }

  get shelf() { return this.world.ports.store ?? (typeof document === "undefined" ? null : localStorage); }
  kept(name) { try { return JSON.parse(this.shelf?.getItem(`spawn6:${name}`) ?? "null"); } catch { return null; } }
  keep(name, value) { try { this.shelf?.setItem(`spawn6:${name}`, JSON.stringify(value)); } catch { this.once(`keep ${name}`, `this browser does not keep the ${name}`); } }
  tell(text) { this.world.ports.page?.toast?.(text); }

  begin(row) {
    const guild = this.kept("guild");
    if (guild !== null && RANKS.includes(guild.rank)) this.world.setPath(row, "guild", guild);
  }

  say(name, to, payload) { const { world } = this, me = world.localPlayer(); world.ports.rooms?.event?.({ id: world.newId(), name, payload, sourceId: me.id, place: me.place, to: to.id, tick: world.tick }); }
  other(thing) { const row = this.world.find(thing); return row?.kind === "player" && row !== this.world.localPlayer() ? row : null; }

  act(name, payload, row) {
    const { world } = this, me = world.localPlayer();
    if (row !== me) { this.once(`act ${name}`, `${name} is said by the player's own body on its own page`); return; }
    if (name === "partyLeave") { world.setPath(me, "party", undefined); return; }
    if (name === "partyPortal") { this.gather(me); return; }
    const other = this.other(payload?.player);
    if (other === null) { this.tell("That player is not here."); return; }
    switch (name) {
      case "partyAdd":
        if (this.partyOf(other) !== null) { this.tell(`${nameOf(other)} is in a party already.`); break; }
        this.asked.add(other.id);
        this.say(PARTY, other, { do: "ask" }); break;
      case "partyCancel": this.asked.delete(other.id); this.say(PARTY, other, { do: "cancel" }); break;
      case "partyJoin": this.join(other); break;
      case "guildAdd": {
        if (me.data.guild === undefined) this.wear(me, { id: world.newId(), name: `${nameOf(me)}'s guild`, rank: "leader" });
        const { id, name: called } = me.data.guild;
        this.say(GUILD, other, { do: "add", id, name: called });
        break;
      }
      case "guildKick": this.say(GUILD, other, { do: "out" }); break;
      case "guildRank": if (payload.rank !== "member" && payload.rank !== "officer") throw new Error('guildRank takes rank "member" or "officer"'); this.say(GUILD, other, { do: "rank", rank: payload.rank }); break;
    }
  }

  wear(me, guild) { this.world.setPath(me, "guild", guild); this.keep("guild", guild ?? null); }

  gather(me) {
    if (this.partyOf(me)?.leader !== true) { this.tell("Only a party's leader asks it to come."); return; }
    for (const row of this.world.playerRows(null)) if (row !== me && row.data.party?.id === me.data.party.id) this.say(PARTY, row, { do: "portal" });
  }

  offer(text, yes) { const { page } = this.world.ports; if (page?.ask) page.ask(text, yes); else page?.toast?.(text); }

  join(other) {
    if (!this.asks.has(other.id)) { this.tell(`${nameOf(other)} has not asked you to a party.`); return; }
    this.joining = other.id;
    this.say(PARTY, other, { do: "join" });
  }

  hear(event) {
    const { world } = this, me = world.localPlayer(), by = world.row(event.sourceId), { payload } = event;
    if (me === null || event.to !== me.id || by?.kind !== "player" || (event.from !== undefined && event.from !== by.id)) return;
    if (event.name === MAIL) { this.lay({ ...payload, from: this.personOf(by), read: false, retracted: false }, me); this.tell(`${nameOf(by)}: ${payload.topic}`); return; }
    if (event.name === NOTE) { this.tell(String(payload.text)); return; }
    if (event.name === PARTY) switch (payload.do) {
      case "ask": this.asks.add(by.id); this.offer(`${nameOf(by)} asks you to a party.`, () => { if (by.alive) this.join(by); }); break;
      case "portal": if (by.data.party?.id !== undefined && by.data.party.id === me.data.party?.id) this.offer(`${nameOf(by)} asks the party to come.`, () => { if (by.alive) world.transfer(me, by.place, world.travel.infront(by)); }); break;
      case "cancel": this.asks.delete(by.id); break;
      case "join":
        if (!this.asked.delete(by.id)) return;
        if (me.data.party === undefined) world.setPath(me, "party", { id: world.newId(), since: world.now() });
        this.say(PARTY, by, { do: "in", id: me.data.party.id });
        break;
      case "in":
        if (this.joining !== by.id) return;
        this.joining = null;
        this.asks.delete(by.id);
        world.setPath(me, "party", { id: payload.id, since: world.now() });
        break;
    }
    else if (event.name === GUILD) {
      const mine = me.data.guild, isOver = mine !== undefined && by.data.guild?.id === mine.id && rankOf(by.data.guild) > rankOf(mine);
      if (payload.do === "add" && mine === undefined) { this.wear(me, { id: payload.id, name: payload.name, rank: "member" }); this.tell(`You are in ${payload.name}.`); }
      else if (payload.do === "out" && isOver) { this.wear(me, undefined); this.tell(`You are no longer in ${mine.name}.`); }
      else if (payload.do === "rank" && isOver && by.data.guild.rank === "leader" && rankOf(payload) >= 0 && payload.rank !== "leader") this.wear(me, { ...mine, rank: payload.rank });
    }
  }

  noted(row, path) { this.world.reader?.whole(row, path); }

  partyOf(row) {
    const { world } = this, own = row.data.party;
    world.noteList();
    this.noted(row, "party");
    if (own === undefined) return null;
    let size = 0, lead = row;
    for (const one of world.playerRows(null)) {
      const its = one.data.party;
      this.noted(one, "party");
      if (its?.id !== own.id) continue;
      size += 1;
      const first = lead.data.party;
      if (its.since < first.since || (its.since === first.since && one.id < lead.id)) lead = one;
    }
    return size < 2 ? null : { id: own.id, leader: lead === row, size };
  }

  guildOf(row) { this.noted(row, "guild"); const { guild } = row.data; return guild === undefined ? null : { ...guild }; }

  personOf(row) { return { userId: row.account?.userId ?? row.id, displayName: nameOf(row) }; }

  mailOf(row) {
    if (row !== this.world.localPlayer()) return NOBODY;
    this.letters ??= Object.freeze((this.kept("mail") ?? []).map((one) => this.letterOf(one, row)));
    return this.letters;
  }

  letterOf(one, row) {
    const { read, ...its } = one, social = this;
    let isRead = read;
    return Object.defineProperty(its, "read", { enumerable: true, get: () => isRead, set(value) { if (value === isRead) return; isRead = value === true; social.keep("mail", social.letters); social.marked(row); } });
  }

  marked(row) { (row.stamps ??= new Map()).set("mail", ++this.world.stamp); }

  lay(one, me) {
    this.letters = Object.freeze([this.letterOf(one, me), ...this.mailOf(me)].slice(0, LETTERS));
    this.keep("mail", this.letters);
    this.marked(me);
  }

  write(row, { to, topic, text }) {
    const { world } = this, me = world.localPlayer(), isWords = (words, most) => typeof words === "string" && words.length > 0 && words.length <= most;
    if (row !== me) throw new Refusal("refused", "a letter is sent from the sender's own body");
    if (!isWords(topic, 32)) throw new Refusal("refused", "a letter's topic has 1 to 32 characters");
    if (!isWords(text, 200)) throw new Refusal("refused", "a letter has 1 to 200 characters");
    const other = this.reached(to);
    if (other === null) throw new Refusal("not_here", "that player is not in this room; a letter reaches only a player who is here");
    const letter = { id: world.newId(), to: this.personOf(other), topic, text, at: world.now() };
    if (other === me) { this.lay({ ...letter, from: this.personOf(me), read: false, retracted: false }, me); return { id: letter.id, at: letter.at }; }
    this.say(MAIL, other, letter);
    this.lay({ ...letter, from: this.personOf(me), read: true, retracted: false }, me);
    return { id: letter.id, at: letter.at };
  }

  reached(to) {
    const said = typeof to === "string" ? to : to?.userId ?? to?.id, bare = String(said ?? "").replace(/^@/, "").toLowerCase();
    for (const row of this.world.playerRows(null)) if (row.id === said || row.account?.userId === said || row.account?.handle?.toLowerCase() === bare || nameOf(row).toLowerCase() === bare) return row;
    return null;
  }

  note(ctx, text, { to } = {}) {
    const { world } = this, me = world.localPlayer(), other = to === undefined || to === null ? (ctx.row.kind === "player" ? ctx.row : me) : this.reached(to);
    if (other === null) { this.once("dm", "messages to a player's phone need Spawn; only a player in the room is told"); return; }
    if (other === me) this.tell(String(text)); else if (me !== null) this.say(NOTE, other, { text: String(text) });
  }

  noteOnce(ctx, key, text, options) {
    const kept = this.kept("notes") ?? {}, mark = `${this.world.site.id ?? ""} ${key}`;
    if (kept[mark]) return;
    this.keep("notes", { ...kept, [mark]: true });
    this.note(ctx, text ?? key, options);
  }
}
