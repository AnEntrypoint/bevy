import { BUSES, busOf, loudAt, brightAt, headOf, cutOf, placeIn, musicPlan, choose, nearOf, pathThrough, bend, REACH } from './audio-plan.mjs';
import { makeVibe } from './vibe.mjs';
import { brings } from '../../spawn/device/lasting.mjs';

const HELD = 96 * 1024 * 1024, JUDGE = 250, READ = 250, CEILING_DB = -1.5, MAKEUP = 10 ** (((CEILING_DB * 0.95) * 0.6) / 20), QUIET = 0.0005;
const Native = globalThis.AudioContext ?? globalThis.webkitAudioContext;
const near = (param, to, ctx, seconds = 0.02) => param.setTargetAtTime(to, ctx.currentTime, seconds);
const plain = (value) => (value === undefined || value === null ? {} : structuredClone(value));

export function makeAudio({ world, game, media, fault, volumes, config = {}, isEar, now, wantsProgram = () => true }) {
  const buses = {}, buffers = new Map(), rows = new Map(), shots = new Map(), layers = new Map(), told = new Set(), at = new Float64Array(7), ear = new Float64Array(7), waits = [];
  let ctx = null, isOn = false, master = null, limiter = null, ducked = null, meter = null, hall = null, wet = 0, lastJudge = 0, born = 0, listenAt = -1e9, held = 0, music = null, own = {}, gains = {}, tap = null, duckAt = null;
  const bins = new Uint8Array(1024), spectrum = new Uint8Array(256), wave = new Float32Array(1024);
  let level = 0;
  const most = config.maxVoices ?? 32, far = config.cullBeyond ?? 200;
  const doors = [];
  let open = 0, isMoved = false;
  function doorOf(place, from) {
    let best = null, least = Infinity;
    for (let i = 0; i < open; i += 1) { const door = doors[i]; if (door.place !== place) continue; const path = from === null ? 0 : pathThrough(door, ear, from); if (path < least) { least = path; best = door; } }
    return best;
  }
  const isNear = (row) => isEar(row) || (open > 0 && doorOf(row.place, null) !== null);
  const shareOf = (row) => (open === 0 || isEar(row) ? 1 : doorOf(row.place, null)?.share ?? 1);
  function door({ place, share, at: face, exit }) {
    if (!(share > 0)) return;
    const its = (doors[open] ??= { place: null, share: 0, at: new Float64Array(3), exit: new Float64Array(3) });
    if (its.place !== place || its.share !== share) { its.place = place; its.share = share; isMoved = true; }
    its.at[0] = face.x; its.at[1] = face.y; its.at[2] = face.z;
    its.exit[0] = exit[0]; its.exit[1] = exit[1]; its.exit[2] = exit[2];
    open += 1;
  }
  const say = (where, error) => { const key = where + (error?.message ?? error); if (!told.has(key)) { told.add(key); fault(where, error); } };

  const gainOf = (name) => { const v = volumes(), said = (gains[name] ?? 1) * (config.gains?.[name] ?? 1); return Math.max(0, said) * (name === 'Master' ? v.all : name === 'Music' ? v.music : name === 'Voice' ? v.voice : 1); };
  function levels() { if (ctx === null) return; near(master.gain, gainOf('Master') * MAKEUP, ctx, 0.03); for (const [name, bus] of Object.entries(buses)) near(bus.gain, gainOf(name), ctx, 0.03); }
  function build() {
    ctx = new Native({ latencyHint: 'interactive' });
    limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = CEILING_DB; limiter.knee.value = 0; limiter.ratio.value = 20; limiter.attack.value = 0.002; limiter.release.value = 0.12;
    master = ctx.createGain();
    master.connect(limiter).connect(ctx.destination);
    for (const name of BUSES) { buses[name] = ctx.createGain(); buses[name].connect(master); }
    ducked = ctx.createGain();
    ducked.connect(buses.Music);
    levels();
    for (const [param, to] of [['value', 1]]) ducked.gain[param] = to;
    ctx.addEventListener('statechange', () => { if (ctx.state === 'running') begin(); });
  }
  function bus(name = 'SFX') {
    if (ctx === null) build();
    if (name === 'Master') return master;
    if (buses[name] === undefined) { buses[name] = ctx.createGain(); buses[name].gain.value = gainOf(name); buses[name].connect(buses.SFX); }
    return buses[name];
  }
  function begin() {
    if (isOn) return;
    isOn = true;
    for (const done of waits.splice(0)) done();
    for (const voice of rows.values()) dress(voice, true);
    tune();
  }
  function wake() {
    if (Native === undefined) return;
    if (ctx === null) build();
    if (ctx.state !== 'running') ctx.resume().catch(() => {}); else begin();
  }

  function buffer(ref) {
    let its = buffers.get(ref);
    if (its === undefined) {
      its = { bytes: 0, used: 0, sound: null, ready: null };
      buffers.set(ref, its);
      its.ready = (async () => {
        const url = media(ref);
        if (url === null || url === undefined) throw new Error(`${ref}: the sound is not on this site`);
        const { answer, bytes } = await brings(url);
        if (bytes === null) throw new Error('the site answered ' + answer.status);
        if (ctx === null) build();
        its.sound = await ctx.decodeAudioData(bytes.buffer);
        its.bytes = its.sound.length * its.sound.numberOfChannels * 4;
        held += its.bytes;
        trim(ref);
        return its.sound;
      })();
      its.ready.catch((error) => { buffers.delete(ref); say(ref, error); });
    }
    its.used = performance.now();
    return its.ready;
  }
  function trim(keep) {
    if (held <= HELD) return;
    const busy = new Set([keep, ...[...rows.values(), ...shots.values(), ...layers.values()].map((voice) => voice.ref)]);
    for (const [ref, its] of [...buffers].sort((a, b) => a[1].used - b[1].used)) { if (held <= HELD) return; if (its.sound !== null && !busy.has(ref)) { held -= its.bytes; buffers.delete(ref); } }
  }

  function reverbOn() {
    const to = Math.max(0, Math.min(1, Number(wet) || 0));
    if (hall === null) {
      if (to === 0) return null;
      const length = Math.floor(ctx.sampleRate * 2.2), tail = ctx.createBuffer(2, length, ctx.sampleRate);
      let seed = 20261224;
      const random = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 2147483648 - 1; };
      for (let side = 0; side < 2; side += 1) { const data = tail.getChannelData(side); let soft = 0; for (let i = 0; i < length; i += 1) { const t = i / length; soft += (random() - soft) * (0.9 - 0.7 * t); data[i] = soft * (1 - t) ** 3; } }
      const convolver = ctx.createConvolver();
      convolver.buffer = tail;
      hall = ctx.createGain();
      hall.gain.value = 0;
      hall.connect(convolver).connect(buses.SFX);
    }
    near(hall.gain, to * 0.7, ctx, 0.1);
    return hall;
  }

  function wire(voice, spec) {
    const out = ctx.createGain();
    out.gain.value = Math.max(0, spec.gain ?? 1);
    voice.out = out;
    voice.isSpatial = spec.spatial === true;
    if (!voice.isSpatial) { out.connect(spec.into ?? bus(spec.bus)); return; }
    voice.pan = ctx.createPanner();
    voice.pan.panningModel = 'equalpower';
    voice.pan.distanceModel = 'linear';
    voice.dull = ctx.createBiquadFilter();
    voice.dull.type = 'lowpass';
    voice.dull.frequency.value = 20000;
    out.connect(voice.dull).connect(voice.pan).connect(bus(spec.bus));
    reach(voice, spec);
    const send = reverbOn();
    if (send !== null) voice.pan.connect(send);
  }
  function reach(voice, spec) {
    voice.near = Math.max(0.01, nearOf(spec.refDistance, spec.maxDistance));
    voice.far = Math.max(voice.near + 0.01, Math.min(far, spec.maxDistance ?? REACH));
    voice.rolloff = Math.max(0, Math.min(1, spec.rolloffFactor ?? 1));
    voice.pan.refDistance = voice.near;
    voice.pan.maxDistance = voice.far;
    voice.pan.rolloffFactor = voice.rolloff;
  }
  function put(voice, x, y, z, isFirst) {
    const { pan } = voice;
    if (!isFirst && Math.abs(voice.x - x) < 0.01 && Math.abs(voice.y - y) < 0.01 && Math.abs(voice.z - z) < 0.01) return;
    voice.x = x; voice.y = y; voice.z = z;
    if (pan.positionX === undefined) { pan.setPosition(x, y, z); return; }
    if (isFirst) { pan.positionX.value = x; pan.positionY.value = y; pan.positionZ.value = z; } else { near(pan.positionX, x, ctx); near(pan.positionY, y, ctx); near(pan.positionZ, z, ctx); }
  }
  const distanceOf = (voice) => Math.hypot(voice.x - ear[0], voice.y - ear[1], voice.z - ear[2]);
  function stop(voice, seconds = 0.03) {
    voice.turn = (voice.turn ?? 0) + 1;
    if (voice.source) { const { source, out } = voice; source.onended = null; near(out.gain, 0, ctx, seconds / 3); try { source.stop(ctx.currentTime + seconds + 0.02); } catch {} setTimeout(() => unplug(voice, source, out), seconds * 1000 + 80); voice.source = null; } else unplug(voice, null, voice.out);
    voice.isPlaying = false;
    voice.out = null;
  }
  function unplug(voice, source, out) { try { source?.disconnect(); out?.disconnect(); } catch {} }

  async function start(voice, spec, head) {
    const turn = (voice.turn = (voice.turn ?? 0) + 1);
    let sound;
    voice.ref = spec.clip;
    try { sound = await buffer(spec.clip); } catch { voice.failed = true; return; }
    if (voice.turn !== turn || !isOn) return;
    const live = voice.spec(), cut = cutOf(live, sound.duration), offset = placeIn(head() ?? 0, live, cut);
    if (offset === null) { voice.over?.('ended'); return; }
    const source = ctx.createBufferSource();
    source.buffer = sound;
    source.playbackRate.value = live.pitch ?? 1;
    if (live.loop) { source.loop = true; source.loopStart = cut.start; source.loopEnd = cut.stop; }
    wire(voice, live);
    if (voice.isSpatial) { voice.where(at); put(voice, at[0], at[1], at[2], true); near(voice.dull.frequency, brightAt(distanceOf(voice), voice.far), ctx); }
    source.connect(voice.out);
    voice.source = source;
    voice.isPlaying = true;
    source.onended = () => { if (voice.source !== source) return; voice.source = null; voice.isPlaying = false; unplug(voice, source, voice.out); voice.out = null; voice.over?.('ended'); };
    if (live.loop) source.start(0, offset); else source.start(0, offset, Math.max(0.001, cut.last - offset));
    voice.began?.(sound.duration);
  }

  const hears = (audio) => !Array.isArray(audio.listeners) || audio.listeners.some((id) => (id?.id ?? id) === world.localPlayer()?.id);
  const CUTS = ['clip', 'loop', 'end', 'loopStart', 'loopEnd', 'spatial', 'bus', 'time', 'timeAt'];
  function dress(voice, isNew) {
    const { row } = voice, audio = row.data?.audio;
    if (!audio || !row.alive) { quiet(voice); rows.delete(row.num); return; }
    if (!isOn) return;
    const kind = audio.kind ?? 'clip', isHeard = hears(audio) && isNear(row);
    voice.isHeard = isHeard;
    if (voice.kind !== kind || voice.script !== audio.script) { quiet(voice); voice.kind = kind; voice.script = audio.script; voice.failed = false; }
    if (!isHeard) { quiet(voice); return; }
    if (kind === 'clip' && !audio.clip) { quiet(voice); say(row.id, new Error(`audio has no clip: ${JSON.stringify(audio).slice(0, 200)}`)); return; }
    if (kind === 'program' || kind === 'vibe') { program(voice, audio, kind); return; }
    const cut = JSON.stringify(CUTS.map((key) => audio[key])), isPaused = audio.paused === true;
    if (voice.cut !== cut || isNew) { if (voice.isPlaying) stop(voice); voice.cut = cut; voice.failed = false; voice.isDone = false; voice.bornAt = now(); }
    if (isPaused) { if (voice.isPlaying) { voice.foldedAt = now(); stop(voice); } voice.isPaused = true; return; }
    if (voice.isPaused) { voice.isPaused = false; if (audio.time === undefined && voice.foldedAt !== undefined) voice.bornAt += now() - voice.foldedAt; }
    if (voice.isPlaying) { near(voice.out.gain, Math.max(0, audio.gain ?? 1) * shareOf(row), ctx); near(voice.source.playbackRate, audio.pitch ?? 1, ctx); if (voice.isSpatial) reach(voice, audio); return; }
    if (voice.isDone || voice.failed || voice.isCut) return;
    if (voice.isStarting) return;
    voice.isStarting = true;
    start(voice, audio, () => headOf(row.data.audio ?? {}, now()) ?? ((audio.pitch ?? 1) * (now() - voice.bornAt)) / 1000).finally(() => { voice.isStarting = false; });
  }
  function quiet(voice) {
    if (voice.hooks) { const { hooks } = voice; voice.hooks = null; try { hooks.dispose?.(); } catch (error) { say(voice.script, error); } const { out } = voice; if (out) { near(out.gain, 0, ctx, 0.01); setTimeout(() => out.disconnect(), 120); } voice.out = null; }
    voice.turn = (voice.turn ?? 0) + 1;
    voice.isMaking = false;
    if (voice.source) stop(voice);
  }
  async function program(voice, audio, kind) {
    const { row } = voice, params = JSON.stringify([audio.params, audio.paused === true]);
    if (voice.out) { near(voice.out.gain, Math.max(0, audio.gain ?? 1) * shareOf(row), ctx); if (voice.isSpatial) reach(voice, audio); }
    if (voice.hooks) { if (voice.params !== params) { voice.params = params; try { voice.hooks.update?.(plain(audio.params), audio.paused === true); } catch (error) { say(audio.script, error); } } return; }
    if (voice.isMaking || voice.failed || !wantsProgram(row)) return;
    voice.isMaking = true;
    const turn = (voice.turn = (voice.turn ?? 0) + 1);
    try {
      const its = kind === 'vibe' ? null : await loadOf(audio.script);
      if (voice.turn !== turn) return;
      const live = row.data.audio;
      wire(voice, { ...live, gain: (live.gain ?? 1) * shareOf(row), spatial: live.spatial ?? (live.maxDistance !== undefined || live.refDistance !== undefined), bus: live.bus ?? (kind === 'vibe' ? 'Music' : 'SFX') });
      if (voice.isSpatial) { voice.where(at); put(voice, at[0], at[1], at[2], true); }
      const input = live.input === undefined ? undefined : tapOf(live.input, voice.out), said = plain(live.params), isPaused = live.paused === true;
      voice.params = JSON.stringify([live.params, isPaused]);
      const hooks = kind === 'vibe' ? makeVibe({ ctx, out: voice.out, row, load: loadOf(live.script, 'pattern'), now, tell: (error) => say(live.script, error), params: said, paused: isPaused }) : its.setup({ ctx, out: voice.out, now: () => ctx.currentTime, roomNow: now, params: said, paused: isPaused, input, on: (name, hear) => { (voice.ears ??= []).push([name, hear]); } });
      voice.hooks = (typeof hooks?.then === 'function' ? await hooks : hooks) ?? {};
      voice.readAt = -1e9;
      voice.isMaking = false;
      if (voice.turn !== turn) { const late = voice.hooks; voice.hooks = null; late.dispose?.(); return; }
      dress(voice, false);
    } catch (error) { voice.isMaking = false; voice.failed = true; say(audio.script, error); }
  }
  async function loadOf(script, wants = 'setup') {
    const load = game.load[script] ?? game.load[String(script).replace(/^\.?\//, '')];
    if (load === undefined) throw new Error('the site has no script ' + script);
    const module = await load();
    if (typeof module[wants] !== 'function') throw new Error(`a sound of this kind exports ${wants}(…)`);
    return module;
  }
  function tapOf(name, out) {
    const its = bus(name), input = ctx.createGain(), next = name === 'Master' ? limiter : BUSES.includes(name) ? master : buses.SFX;
    its.disconnect();
    its.connect(input);
    out.disconnect();
    out.connect(next);
    tap = { its, next };
    return input;
  }

  const placeRow = (event) => event.sourceId === undefined || event.sourceId === null ? null : world.row(event.sourceId);
  function playSound(event) {
    const { payload } = event;
    if (!isOn || !payload?.clip) return;
    const source = placeRow(event), id = payload.soundId ?? event.id;
    if (payload.mode === 'restart') for (const [other, shot] of shots) if (shot.sourceId === event.sourceId && shot.ref === payload.clip) { stop(shot); shots.delete(other); shot.ended?.('replaced'); }
    const isSpatial = payload.position !== undefined && payload.position !== null || payload.follow === true;
    const { x = 0, y = 0, z = 0 } = payload.position ?? {};
    const spec = { clip: payload.clip, gain: payload.volume ?? payload.gain ?? 1, pitch: payload.pitch, loop: payload.loop, bus: busOf(payload.clip, payload.bus), spatial: isSpatial, maxDistance: payload.maxDistance, refDistance: payload.refDistance, rolloffFactor: payload.rolloffFactor };
    const shot = { id, ref: payload.clip, sourceId: event.sourceId, priority: payload.priority ?? 0, born: (born += 1), loud: 1, spec: () => spec, isShot: true };
    shot.where = (out) => { if (payload.follow === true && source !== null && source.alive) world.poseOf(source, out, true); else { out[0] = x; out[1] = y; out[2] = z; } };
    if (isSpatial) { shot.where(at); if (loudAt(Math.hypot(at[0] - ear[0], at[1] - ear[1], at[2] - ear[2]), nearOf(spec.refDistance, spec.maxDistance), Math.min(far, spec.maxDistance ?? REACH), spec.rolloffFactor) < QUIET && !spec.loop && payload.onPlaying === undefined) return; }
    const say_ = (reason) => { shots.delete(id); if (source !== null && source.alive) world.soundEnded(source, { soundId: id, clip: payload.clip, reason }); };
    shot.over = say_;
    shot.ended = say_;
    shot.began = (durationSeconds) => { if (source !== null) world.soundPlaying?.(source, { soundId: id, clip: payload.clip, durationSeconds, onPlaying: payload.onPlaying }); };
    shots.set(id, shot);
    start(shot, spec, () => 0);
  }
  function stopSound(event) {
    const id = event.payload?.soundId, shot = shots.get(id);
    if (shot === undefined) return;
    stop(shot, 0.06);
    shot.ended('stopped');
  }

  function tune() {
    if (!isOn) return;
    const plan = musicPlan(music, own), fade = (name) => plan[name]?.fade, leaving = new Set();
    for (const [name, playing] of layers) if (playing.layer.ref !== plan[name]?.ref || playing.layer.at !== plan[name]?.at) { leaving.add(name); const seconds = Math.max(0.02, fade(name) ?? (plan[name] ? 0.8 : music?.fade ?? 0.8)); stop(playing, seconds); layers.delete(name); }
    for (const [name, layer] of Object.entries(plan)) {
      const has = layers.get(name);
      if (has !== undefined) { if (has.layer.volume !== layer.volume && has.out) near(has.out.gain, layer.volume ?? 1, ctx, Math.max(0.01, (layer.fade ?? 0.1) / 3)); has.layer = layer; continue; }
      const spec = { clip: layer.ref, loop: layer.loop !== false, gain: 0, bus: layer.bus, into: layer.bus === 'Music' ? ducked : undefined };
      const voice = { ref: layer.ref, layer, spec: () => spec, started: now(), isFirst: !leaving.has(name) };
      voice.began = () => { const seconds = layer.fade ?? (voice.isFirst ? 0 : 0.8), t = ctx.currentTime; voice.out.gain.setValueAtTime(0, t); voice.out.gain.linearRampToValueAtTime(voice.layer.volume ?? 1, t + Math.max(0.02, seconds)); };
      layers.set(name, voice);
      start(voice, spec, () => Math.max(0, now() - (layer.at ?? voice.started)) / 1000);
    }
    const duck = music?.duck;
    if (duck && duck.at !== duckAt) {
      duckAt = duck.at;
      const passed = Math.max(0, now() - duck.at) / 1000, length = duck.duration ?? 1, t = ctx.currentTime, { gain } = ducked;
      if (passed < length) { gain.cancelScheduledValues(t); gain.setValueAtTime(gain.value, t); gain.linearRampToValueAtTime(Math.max(0, duck.gain), t + 0.2); gain.setValueAtTime(Math.max(0, duck.gain), t + Math.max(0.2, length - passed)); gain.linearRampToValueAtTime(1, t + Math.max(0.2, length - passed) + 0.3); }
    }
  }

  function judge() {
    const live = [];
    for (const voice of rows.values()) {
      const audio = voice.row.data?.audio;
      if (!audio || voice.isHeard !== true || (audio.kind ?? 'clip') !== 'clip' || voice.isDone || voice.failed || audio.paused === true) continue;
      voice.priority = audio.priority ?? 0;
      voice.loud = (audio.gain ?? 1) * shareOf(voice.row);
      if (audio.spatial !== false && voice.spec().spatial) { voice.where(at); voice.loud *= loudAt(Math.hypot(at[0] - ear[0], at[1] - ear[1], at[2] - ear[2]), nearOf(audio.refDistance, audio.maxDistance), Math.min(far, audio.maxDistance ?? REACH), audio.rolloffFactor ?? 1); }
      live.push(voice);
    }
    for (const shot of shots.values()) live.push(shot);
    const kept = choose(live, most);
    live.forEach((voice, order) => {
      const isCut = order >= kept || (voice.loud < QUIET && !voice.isShot);
      if (voice.isShot) { if (isCut && voice.isPlaying) { stop(voice); voice.ended('dropped'); } return; }
      if (isCut === (voice.isCut ?? false)) return;
      voice.isCut = isCut;
      if (isCut) stop(voice); else dress(voice, false);
    });
  }

  const api = {
    get context() { if (ctx === null && Native !== undefined) build(); return ctx; },
    get on() { return isOn; },
    get level() { return level; },
    spectrum,
    bus,
    buffer: (ref) => buffer(String(ref)),
    ready: () => (isOn ? Promise.resolve() : new Promise((done) => waits.push(done))),
    wake,
    prepare() { if (ctx === null && Native !== undefined) build(); },
    levels,
    seen(isSeen) { if (ctx !== null && isOn && isSeen && ctx.state !== 'running') ctx.resume().catch(() => {}); },
    row(row, isNew = false) {
      if (row.kind === 'world' || row.kind === 'place') return;
      if (!row.data?.audio) { const had = rows.get(row.num); if (had) { quiet(had); rows.delete(row.num); } return; }
      let voice = rows.get(row.num);
      if (voice === undefined || voice.row !== row) {
        if (voice !== undefined) quiet(voice);
        voice = { row, born: (born += 1), loud: 1, priority: 0, where: (out) => { world.poseOf(row, out, true); if (open > 0 && !isEar(row)) { const its = doorOf(row.place, out); if (its !== null) bend(its, ear, out); } } };
        voice.spec = () => { const audio = row.data.audio ?? {}; return { ...audio, gain: (audio.gain ?? 1) * shareOf(row), bus: busOf(audio.clip ?? '', audio.bus), spatial: audio.spatial !== false }; };
        voice.over = (reason) => { voice.isDone = true; if (row.alive) world.soundEnded(row, { soundId: row.id, clip: voice.ref, reason }); };
        voice.began = (durationSeconds) => world.soundPlaying?.(row, { soundId: row.id, clip: voice.ref, durationSeconds, onPlaying: row.data.audio?.onPlaying });
        rows.set(row.num, voice);
      }
      dress(voice, isNew);
    },
    gone(row) { const voice = rows.get(row.num); if (voice === undefined) return; quiet(voice); rows.delete(row.num); },
    through(each) {
      const was = open;
      open = 0;
      isMoved = false;
      each?.(door);
      if (isOn && (isMoved || was !== open)) for (const voice of [...rows.values()]) if (!isEar(voice.row) && (voice.isHeard === true || isNear(voice.row))) dress(voice, false);
    },
    again() { for (const voice of [...rows.values()]) dress(voice, false); },
    event(event) {
      if (event.name === 'playSound') playSound(event);
      else if (event.name === 'stopSound') stopSound(event);
      else if (event.name === 'preload') { for (const ref of event.payload?.refs ?? []) if (/\.(mp3|wav|flac|ogg|m4a|opus)(\?|$)/i.test(ref) && Native !== undefined) buffer(ref).catch(() => {}); } else if (event.sourceId !== undefined) for (const voice of rows.values()) if (voice.ears !== undefined && voice.row.id === event.sourceId) for (const [name, hear] of voice.ears) if (name === event.name) try { hear(event.payload); } catch (error) { say(voice.script, error); }
    },
    music(next, mine) { music = next; own = mine; tune(); },
    gains(next) { gains = next ?? {}; levels(); },
    reverb(to) { if (to === wet) return; wet = to; if (isOn) { const send = reverbOn(); if (send !== null) for (const voice of [...rows.values(), ...shots.values()]) if (voice.isSpatial && voice.out) voice.pan.connect(send); } },
    frame(ms, pose) {
      if (!isOn) return;
      ear.set(pose);
      const { listener } = ctx, [x, y, z, a, b, c, w] = pose;
      const fx = -2 * (a * c + w * b), fy = -2 * (b * c - w * a), fz = -(1 - 2 * (a * a + b * b)), ux = 2 * (a * b - w * c), uy = 1 - 2 * (a * a + c * c), uz = 2 * (b * c + w * a);
      if (listener.positionX !== undefined) {
        const last = api.heardAt ??= new Float64Array(9).fill(NaN), next = [x, y, z, fx, fy, fz, ux, uy, uz], params = api.params ??= ['positionX', 'positionY', 'positionZ', 'forwardX', 'forwardY', 'forwardZ', 'upX', 'upY', 'upZ'].map((name) => listener[name]);
        for (let i = 0; i < 9; i += 1) if (!(Math.abs(last[i] - next[i]) < 0.002)) { if (Number.isNaN(last[i])) params[i].value = next[i]; else near(params[i], next[i], ctx); last[i] = next[i]; }
      } else { listener.setPosition(x, y, z); listener.setOrientation(fx, fy, fz, ux, uy, uz); }
      for (const voice of rows.values()) if (voice.isSpatial && voice.out) { voice.where(at); put(voice, at[0], at[1], at[2], false); }
      for (const voice of shots.values()) if (voice.isSpatial && voice.out) { voice.where(at); put(voice, at[0], at[1], at[2], false); }
      if (ms - lastJudge > JUDGE) {
        lastJudge = ms;
        for (const list of [rows, shots]) for (const voice of list.values()) if (voice.isSpatial && voice.out) near(voice.dull.frequency, brightAt(distanceOf(voice), voice.far), ctx, 0.08);
        judge();
      }
      if (meter !== null) {
        if (ms - listenAt > 1000) { master.disconnect(meter); meter = null; level = 0; spectrum.fill(0); } else {
          meter.getFloatTimeDomainData(wave);
          let sum = 0;
          for (const s of wave) sum += s * s;
          level = Math.min(1, Math.sqrt(sum / wave.length) * 2.5);
          meter.getByteFrequencyData(bins);
          const top = ctx.sampleRate / 2;
          for (let i = 0; i < 256; i += 1) spectrum[i] = bins[Math.min(bins.length - 1, Math.round(((20 * 1000 ** (i / 255)) / top) * bins.length))];
        }
      }
    },
    listen() { listenAt = performance.now(); if (isOn && meter === null) { meter = ctx.createAnalyser(); meter.fftSize = 2048; meter.smoothingTimeConstant = 0.6; master.connect(meter); } },
    readout(num) {
      const voice = rows.get(num);
      if (!voice?.hooks?.readout) return undefined;
      const ms = performance.now();
      if (ms - voice.readAt >= READ) { voice.readAt = ms; try { voice.said = voice.hooks.readout(); } catch (error) { say(voice.script, error); voice.said = undefined; } }
      return voice.said;
    },
    vibe: (num) => rows.get(num)?.hooks?.vibe?.() ?? null,
    get count() { let playing = 0; for (const list of [rows, shots, layers]) for (const voice of list.values()) if (voice.source || voice.hooks) playing += 1; return playing; },
    close() { for (const voice of rows.values()) quiet(voice); ctx?.close().catch(() => {}); tap = null; },
  };
  return api;
}
