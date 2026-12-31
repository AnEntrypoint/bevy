export class Player extends String {
  constructor(id, number) {
    super(id);
    this.number = number;
    this.id = id;
    this.name = '';
    this.guest = true;
    this.person = undefined;
    this.here = false;
    this.spectating = false;
    this.talking = false;
    this.god = false;
    this.builds = false;
    this.mods = false;
    this.left = null;
    this.right = null;
    this.game = null;
    this.room = null;
    this.guild = null;
    this.den = null;
    this.owns = [];
    this.liked = false;
    this.waitlisted = false;
    this.wisps = [];
    this.friends = [];
  }
}

export const idText = (number, rest) => number.toString(16).padStart(8, '0') + rest.toString(16).padStart(8, '0');

export class Players {
  constructor(changed = () => {}, looks = {}) {
    this.byNumber = new Map();
    this.changed = changed;
    this.looks = looks;
  }

  at(number) {
    if (number === 0) return null;
    let player = this.byNumber.get(number);
    if (!player) this.add(player = new Player(idText(number, 0), number));
    return player;
  }

  here() {
    return [...this.byNumber.values()].filter((player) => player.here);
  }

  add(player) {
    const { looks } = this;
    if (looks.pictureOf) player.picture = (wide) => looks.pictureOf(player.person || player.id, wide);
    if (looks.figureOf) player.figure = () => looks.figureOf(player.person || player.id);
    Object.defineProperty(player, 'party', { configurable: true, enumerable: true, get: () => looks.partyOf?.(player) ?? null });
    this.byNumber.set(player.number, player);
    return player;
  }

  learn({ number, id, name, guest, person, spectating }) {
    let player = this.byNumber.get(number);
    if (!player || (player.id !== id && player !== me)) this.add(player = new Player(id, number));
    const moved = player.name !== name || player.person !== person;
    Object.assign(player, { here: true, guest, spectating: Boolean(spectating) });
    if (player !== me && moved) {
      player.name = name;
      player.person = person;
      this.changed(number);
    }
    return player;
  }
}

export let me = null;
export let chat = null;
export let room = null;

export function beMe(player, own) {
  for (const key of Object.keys(own ?? {})) Object.defineProperty(player, key, { configurable: true, enumerable: true, get: () => own[key] });
  player.here = true;
  me = player;
}

export function spectate(watches) {
  me = watches ? null : me;
}

export function beRoom(nextRoom, nextChat) {
  room = nextRoom;
  chat = nextChat;
}
