export const MARKS = new Set(["milestone", "stat"]);
const MOST = 100, WORDS = 40;

export class Marks {
  constructor(world, social, once) {
    this.world = world;
    this.social = social;
    this.once = once;
    this.all = null;
  }

  get shelf() { return `marks:${this.world.site.id ?? ""}`; }
  get kept() { return (this.all ??= { milestones: {}, stats: {}, ...this.social.kept(this.shelf) }); }

  isMine({ audience, sourceId, place }) {
    const { world } = this, only = audience?.player ?? (audience?.kind === "player" ? audience.id : null), by = world.row(sourceId), me = world.localPlayer();
    return me !== null && (only !== null ? world.find(only) === me : by?.kind === "player" ? by === me : place === me.place);
  }

  worded(act, field, text) {
    if (typeof text !== "string" || text.length === 0 || text.length > WORDS) throw new Error(`${act}: ${field} has 1 to ${WORDS} characters`);
    return text;
  }

  take(event) {
    if (!this.isMine(event)) return;
    if (event.name === "milestone") this.milestone(event.payload); else this.stat(event.payload);
    this.social.keep(this.shelf, this.kept);
  }

  milestone({ step, name }) {
    if (step === undefined && name === undefined) throw new Error("milestone needs a step or a name");
    const { milestones } = this.kept, key = name === undefined ? `step ${step}` : this.worded("milestone", "name", name);
    if (milestones[key] !== undefined) return;
    if (Object.keys(milestones).length >= MOST) { this.once(`milestone ${key}`, `milestone ${key} is not counted: a game keeps ${MOST} names`); return; }
    milestones[key] = step ?? null;
    const its = this.world.root.data.achievements?.[key];
    if (its) this.social.tell(`${its.name}: ${its.description}`);
  }

  stat({ name, value = 1, by, vs }) {
    const { stats } = this.kept, amount = Number(value);
    this.worded("stat", "name", name);
    if (!Number.isFinite(amount)) throw new Error(`stat ${name}: value is no number`);
    if (stats[name] === undefined && Object.keys(stats).length >= MOST) { this.once(`stat ${name}`, `stat ${name} is not counted: a game keeps ${MOST} names`); return; }
    const its = (stats[name] ??= { total: 0, parts: {} });
    its.total += amount;
    if (by === undefined) return;
    const part = vs === undefined ? this.worded("stat", "by", by) : `${this.worded("stat", "by", by)} > ${this.worded("stat", "vs", vs)}`;
    if (its.parts[part] === undefined && Object.keys(its.parts).length >= MOST) { this.once(`stat ${name} ${part}`, `stat ${name}: ${part} counts with no split, ${MOST} parts are kept`); return; }
    its.parts[part] = (its.parts[part] ?? 0) + amount;
  }
}
