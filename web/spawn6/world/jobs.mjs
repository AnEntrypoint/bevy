import { Refusal } from "../../spawn/core/refusal.mjs";

const KEPT = 200, AWAY = "service_unavailable", PAUSE_MS = 500;
const canRetry = (error) => (error instanceof Refusal ? error.word === "lost" && error.retriable === true : error.retriable ?? false);
const minds = () => import("../../spawn/core/minds.mjs");
const TEXT = { kind: "text" };
const wordsOf = (v) => (typeof v === "string" ? v : v === undefined || v === null ? "" : JSON.stringify(v));

function wordsAlone({ media }) { if (media?.length) throw new Refusal("refused", "the browser's own model is given words alone"); }

async function chat({ system, message, prompt, conversationId, ...more }, onPart) {
  wordsAlone(more);
  let told = 0;
  const { text } = await (await minds()).prompt({ system: wordsOf(system), user: wordsOf(message ?? prompt), conversation: conversationId ?? null }, ["text"], () => TEXT, ({ text: so }) => { onPart({ text: so.slice(told), first: told === 0 }); told = so.length; });
  return { text };
}

const SPOKEN = new Set(["en", "de", "es", "fr", "ja"]);

export function spoken() {
  const lang = globalThis.document?.documentElement?.lang?.slice(0, 2).toLowerCase();
  return { expectedOutputs: [{ type: "text", languages: [SPOKEN.has(lang) ? lang : "en"] }] };
}

async function generate({ system, message, prompt, schema, ...more }) {
  wordsAlone(more);
  const model = globalThis.LanguageModel, tongue = spoken();
  if (model === undefined || (await model.availability(tongue)) !== "available") throw new Refusal("lost", "this browser has no model of its own");
  const session = await model.create(system === undefined ? tongue : { ...tongue, initialPrompts: [{ role: "system", content: wordsOf(system) }] });
  try { return { object: JSON.parse(await session.prompt(wordsOf(message ?? prompt), { responseConstraint: schema ?? { type: "object" } })) }; } finally { session.destroy?.(); }
}

const share = (v) => Math.min(1, Math.max(0, Number(v) || 0));

function answerOf({ type, criteria }, name, said) {
  if (type === "choice") {
    const options = Object.keys(criteria), raw = options.map((option) => share(said[option])), sum = raw.reduce((a, b) => a + b, 0);
    const probabilities = Object.fromEntries(options.map((option, i) => [option, sum > 0 ? raw[i] / sum : 1 / options.length]));
    return { type, choice: options.reduce((best, option) => (probabilities[option] > probabilities[best] ? option : best)), probabilities };
  }
  if (type === "score") {
    const last = criteria.length - 1, score = Math.min(last, Math.max(0, Number(said[name]) || 0)), low = Math.floor(score);
    return { type, score, probabilities: criteria.map((_, i) => (i === low ? 1 - (score - low) : i === low + 1 ? score - low : 0)) };
  }
  return { type: "boolean", probability: share(said[name]) };
}

async function decide({ state = {}, questions = {}, ...more }) {
  wordsAlone(more);
  const { odds } = await minds(), answers = {};
  for (const [name, question] of Object.entries(questions)) answers[name] = answerOf(question, name, await odds({ [name]: question }, state));
  return { answers };
}

export class Jobs {
  constructor(world, once) {
    this.world = world;
    this.once = once;
    this.results = new Map();
    this.twins = new Map();
  }

  start(ctx, kind, args, done, more) {
    const { world } = this, id = world.newId(), options = typeof done === "string" ? {} : more ?? {}, began = performance.now();
    if (world.quiet) return id;
    const { dedupeKey } = options, isDropped = () => dedupeKey !== undefined && this.twins.get(dedupeKey) !== id;
    if (dedupeKey !== undefined) this.twins.set(dedupeKey, id);
    const onPart = (part) => { if (!isDropped() && typeof options.onPart === "function") world.life.later(ctx, () => options.onPart(part)); };
    const tries = { count: 0, isOver: false };
    const result = this.timed(this.tried(tries, options.retries ?? 0, (attempt) => this.work(ctx, id, kind, world.plain(args ?? {}), onPart, attempt, options)), options.deadlineMs).then((data) => ({ ok: true, data }), (error) => {
      const isKnown = error instanceof Refusal, code = !isKnown ? error.code ?? "job_failed" : error.word === "lost" ? AWAY : error.word;
      tries.isOver = true;
      this.once(`job ${kind}`, `${kind}: ${error.message}; the game is told so`);
      return { ok: false, error: { message: error.message, code, retriable: canRetry(error), attempts: Math.max(1, tries.count), ...(code === "timeout" ? { deadlineExceeded: true } : {}), ...(error.retryAfterMs === undefined ? {} : { retryAfterMs: error.retryAfterMs }), ...(error.details === undefined ? {} : { details: error.details }) } };
    }).then((its) => {
      const whole = { ...its, durationMs: Math.round(performance.now() - began) };
      if (isDropped()) return { ok: false, error: { message: "a later job has the same dedupeKey", code: "canceled", retriable: false, attempts: Math.max(1, tries.count) }, durationMs: whole.durationMs };
      if (dedupeKey !== undefined) this.twins.delete(dedupeKey);
      if (typeof done === "function") world.life.later(ctx, () => done(whole));
      else if (typeof done === "string" && ctx.mount) world.life.later(ctx, () => world.life.call(ctx.mount, done, whole, more));
      return whole;
    });
    this.results.set(id, result);
    if (this.results.size > KEPT) this.results.delete(this.results.keys().next().value);
    return id;
  }

  async tried(tries, retries, ask) {
    for (;;) {
      tries.count += 1;
      try { return await ask(tries.count); } catch (error) {
        if (tries.isOver || tries.count > retries || !canRetry(error)) throw error;
        await new Promise((go) => setTimeout(go, error.retryAfterMs ?? PAUSE_MS * 2 ** (tries.count - 1)));
        if (tries.isOver) throw error;
      }
    }
  }

  timed(work, ms) {
    if (!(ms > 0)) return work;
    return new Promise((done, fail) => {
      const bell = setTimeout(() => fail(new Refusal("timeout", "no answer in time")), ms);
      work.then(done, fail).finally(() => clearTimeout(bell));
    });
  }

  async work(ctx, id, kind, args, onPart, attempt, { count }) {
    const { world } = this, own = `jobs/${kind}.js`;
    if (count !== undefined) throw Object.assign(new Error("a job's gpu export does not run on this site"), { code: "gpu.none", retriable: false });
    if (world.scripts.known(own)) return this.own(own, { id, jobId: kind, attempt }, args, onPart);
    switch (kind) {
      case "text:check": return { ok: true };
      case "llm:chat": return chat(args, onPart);
      case "llm:generate": return generate(args);
      case "llm:clear": (await minds()).forget(args.conversationId); return {};
      case "jev:decide": return decide(args);
      case "mail:send": return world.services.social.write(ctx.row, args);
      case "chat:send": {
        const scope = args.scope ?? "say", text = wordsOf(args.text).slice(0, 200);
        if (ctx.row.kind !== "player") throw new Refusal("refused", "a line is sent from the player's own body");
        world.pageContext(ctx.row).emit("say", { text, scope });
        return { scope, at: world.now() };
      }
      case "chat:history": return { lines: world.life.lines.filter((line) => line.scope === (args.scope ?? "say")).slice(-50) };
      default: throw new Refusal("lost", `${kind} is a service of Spawn and not on this site`);
    }
  }

  async own(path, job, args, onPart) {
    const module = await this.world.scripts.load(path);
    if (typeof module?.run !== "function") throw new Error(`${path} exports no run(job, args)`);
    const out = await module.run(job, args);
    if (typeof out?.[Symbol.asyncIterator] !== "function") return out;
    for (;;) {
      const { done, value } = await out.next();
      if (done) return value;
      onPart(value);
    }
  }

  result(id) { return this.results.get(id) ?? Promise.resolve({ ok: false, error: { message: "there is no such job", code: "not_found", retriable: false, attempts: 0 }, durationMs: 0 }); }
}
