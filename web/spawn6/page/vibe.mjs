import { compile, midiOf } from '../builtin/vibe.mjs';

const AHEAD = 0.18, EVERY = 40, SYNTHS = { sine: 'sine', triangle: 'triangle', square: 'square', sawtooth: 'sawtooth' };
const DRUMS = { bd: 'kick', kick: 'kick', sn: 'snare', snare: 'snare', cp: 'snare', clap: 'snare', hh: 'hat', hat: 'hat', ride: 'hat', tom: 'tom' };
const hertz = (note) => 440 * 2 ** ((note - 69) / 12);

export function makeVibe({ ctx, out, row, load, now, tell, params, paused }) {
  let pattern = null, isPaused = paused, cycle = 0, from = ctx.currentTime + 0.1, base = 0, cps = 0.5, live = true, noise = null;
  const triggers = [], voices = new Map(), told = new Set();
  const hiss = () => { if (noise === null) { noise = ctx.createBuffer(1, ctx.sampleRate, ctx.sampleRate); const data = noise.getChannelData(0); let seed = 7; for (let i = 0; i < data.length; i += 1) { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; data[i] = seed / 2147483648 - 1; } } return noise; };
  let module = null;
  const make = (said) => { pattern = compile(module, said, { bpm: row.data.audio?.bpm ?? 120, now: now() / 1000, random: Math.random }); };
  load.then((its) => { if (typeof its.pattern !== 'function') throw new Error('a vibe exports pattern(ctx)'); module = its; make(params); }).catch(tell);

  function play(event, when, length) {
    const { value } = event, name = String(value.s ?? 'triangle'), gain = Math.max(0, Math.min(2, value.gain ?? 1)), amp = ctx.createGain(), nodes = [], last = [];
    const attack = value.attack ?? 0.002, decay = value.decay ?? 0.08, sustain = value.sustain ?? 0.6, release = value.release ?? 0.06, end = when + length;
    let head = amp;
    const chain = (node) => { head.connect(node); head = node; nodes.push(node); };
    if (value.lpf) { const f = ctx.createBiquadFilter(); f.type = 'lowpass'; f.frequency.value = value.lpf; chain(f); }
    if (value.hpf) { const f = ctx.createBiquadFilter(); f.type = 'highpass'; f.frequency.value = value.hpf; chain(f); }
    if (value.pan !== undefined) { const p = ctx.createStereoPanner(); p.pan.value = Math.max(-1, Math.min(1, value.pan)); chain(p); }
    head.connect(out);
    const drum = DRUMS[name] ?? DRUMS[name.split('_')[0]], note = value.note === undefined || value.note === null ? null : midiOf(value.note);
    const shape = (peak, seconds) => { amp.gain.setValueAtTime(0, when); amp.gain.linearRampToValueAtTime(peak, when + attack); amp.gain.exponentialRampToValueAtTime(0.0001, when + seconds); };
    if (drum === 'kick' || drum === 'tom') { const o = ctx.createOscillator(); o.frequency.setValueAtTime(drum === 'kick' ? 150 : 220, when); o.frequency.exponentialRampToValueAtTime(drum === 'kick' ? 45 : 90, when + 0.09); o.connect(amp); shape(gain, 0.28); o.start(when); o.stop(when + 0.3); last.push(o); } else if (drum) {
      const n = ctx.createBufferSource(), f = ctx.createBiquadFilter();
      n.buffer = hiss(); f.type = 'highpass'; f.frequency.value = drum === 'hat' ? 7000 : 1400;
      n.connect(f).connect(amp); shape(gain * 0.6, drum === 'hat' ? 0.06 : 0.18); n.start(when, 0, 0.3); last.push(n); nodes.push(f);
    } else {
      const o = ctx.createOscillator();
      o.type = SYNTHS[name] ?? 'triangle';
      o.frequency.value = hertz(note ?? 60);
      o.connect(amp);
      amp.gain.setValueAtTime(0, when); amp.gain.linearRampToValueAtTime(gain * 0.4, when + attack); amp.gain.linearRampToValueAtTime(gain * 0.4 * sustain, when + attack + decay); amp.gain.setValueAtTime(gain * 0.4 * sustain, Math.max(when + attack + decay, end)); amp.gain.linearRampToValueAtTime(0, Math.max(when + attack + decay, end) + release);
      o.start(when); o.stop(Math.max(when + attack + decay, end) + release + 0.01); last.push(o);
      if (SYNTHS[name] === undefined && !told.has(name)) { told.add(name); tell(new Error(`the sample bank "${name}" is Spawn's and not on this site: a plain tone plays its notes`)); }
    }
    last[0].onended = () => { amp.disconnect(); for (const node of nodes) node.disconnect(); };
    triggers.push({ sample: name, when, gain });
    if (triggers.length > 64) triggers.shift();
    voices.set(value.channel ?? name, { sample: name, channel: value.channel ?? name, gain, kind: SYNTHS[name] ? 'synth' : 'sample' });
  }
  const timer = setInterval(() => {
    if (!live || pattern === null || isPaused || ctx.state !== 'running') return;
    try {
      if (pattern.cps !== cps) { base += (ctx.currentTime - from) * cps; from = ctx.currentTime; cps = pattern.cps; }
      if (cycle < base + (ctx.currentTime - from) * cps - 0.25) cycle = base + (ctx.currentTime - from) * cps;
      const until = base + (ctx.currentTime + AHEAD - from) * cps;
      if (until <= cycle) return;
      for (const event of pattern.events(cycle, until)) play(event, Math.max(ctx.currentTime, from + (event.at - base) / cps), event.length / cps);
      cycle = until;
    } catch (error) { live = false; tell(error); }
  }, EVERY);
  return {
    update(next, pause) {
      params = next;
      if (pause !== isPaused) { isPaused = pause; if (pause) base += (ctx.currentTime - from) * cps; from = ctx.currentTime; cycle = base; }
      if (module !== null) try { make(next); } catch (error) { tell(error); }
    },
    dispose() { live = false; clearInterval(timer); },
    vibe() {
      const at = isPaused ? base : base + (ctx.currentTime - from) * cps, beat = at * 4;
      return { playing: live && !isPaused && pattern !== null, bpm: cps * 240, bar: Math.floor(at), barPos: at % 1, beat: Math.floor(beat), beatPos: beat % 1, cycle: Math.floor(at), cyclePos: at % 1, voices: [...voices.values()], triggers: triggers.map(({ sample, when }) => ({ sample, when, ageSec: Math.max(0, ctx.currentTime - when) })) };
    },
  };
}
