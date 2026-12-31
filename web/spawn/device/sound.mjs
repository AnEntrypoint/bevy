import { mediaUrl, codeUrl } from "./site.mjs";
import { asker, missing } from "./faults.mjs";

const levels = { all: 1, music: 1, voice: 1 }, buses = new Set(), dials = new Set(), players = new Set(), contexts = new Set();
const near = (param, to, context) => param.setTargetAtTime(to, context.currentTime, 0.03);
const MUTE = "spawn-mute";
let muted = false;
try { muted = globalThis.localStorage?.getItem(MUTE) === "1"; } catch { muted = false; }
const overall = () => (muted ? 0 : levels.all);
export const isMuted = () => muted;
export function setMuted(is) {
  muted = !!is;
  try { if (muted) globalThis.localStorage?.setItem(MUTE, "1"); else globalThis.localStorage?.removeItem(MUTE); } catch {}
  setLevels({});
}
export function setLevels(said) {
  Object.assign(levels, said);
  for (const { gain, context } of buses) near(gain.gain, overall(), context);
  for (const { gain, context, name } of dials) near(gain.gain, levels[name], context);
  for (const audio of players) audio.level();
}
let pressed = false;
export function wakeSound() {
  pressed = true;
  for (const context of contexts) if (context.state === "suspended" || context.state === "interrupted") context.resume().catch(() => {});
}
export function soundSeen(visible) { if (visible && pressed) wakeSound(); }

function dialled(node, name) {
  if (node.dialled !== undefined) return;
  const context = node.context, dial = GainNode ? new GainNode(context, { gain: levels[name] }) : null;
  const join = AudioNode.prototype.connect, part = AudioNode.prototype.disconnect;
  Object.defineProperties(node, {
    dialled: { value: name },
    connect: { value: (to, ...ports) => { join.call(dial, to, ...ports); return to; } },
    disconnect: { value: (...of) => part.apply(dial, of) },
  });
  join.call(node, dial);
  dials.add({ gain: dial, context, name });
}

const LOUD_S = 0.4, PARTS = 4, AT_ONCE = 1 << 20;
export async function weighed(buffer) {
  const { length, numberOfChannels: wide, sampleRate } = buffer, part = Math.max(1, Math.round((sampleRate * LOUD_S) / PARTS));
  const sums = new Float64Array(Math.ceil(length / part));
  let peak = 0, first = 0, read = 0;
  for (let c = 0; c < wide; c++) {
    const wave = buffer.getChannelData(c);
    if (length > 0 && Math.abs(wave[0]) > Math.abs(first)) first = wave[0];
    for (let p = 0, i = 0; p < sums.length; p++) {
      const end = Math.min(length, i + part);
      let sum = 0;
      for (; i < end; i++) { const s = wave[i], a = s < 0 ? -s : s; if (a > peak) peak = a; sum += s * s; }
      sums[p] += sum;
      if ((read += part) >= AT_ONCE) { read = 0; await new Promise((r) => setTimeout(r, 0)); }
    }
  }
  let all = 0, most = 0;
  for (let p = 0; p < sums.length; p++) {
    all += sums[p];
    if (p + PARTS > sums.length && p !== 0) continue;
    let sum = 0;
    for (let k = p; k < Math.min(sums.length, p + PARTS); k++) sum += sums[k];
    most = Math.max(most, sum / ((Math.min(length, (p + PARTS) * part) - p * part) * wide));
  }
  return Object.assign(buffer, { peak, first, loudest: Math.sqrt(most), mean: length > 0 ? Math.sqrt(all / (length * wide)) : 0 });
}

const Native = globalThis.AudioContext ?? globalThis.webkitAudioContext;
export const AudioContext = Native && class AudioContext extends Native {
  #bus; #worklet;
  constructor(options) {
    super(options);
    const speaker = super.destination, bus = super.createGain();
    bus.gain.value = overall();
    bus.connect(speaker);
    Object.defineProperty(bus, "maxChannelCount", { get: () => speaker.maxChannelCount || 2 });
    this.#bus = bus;
    const worklet = super.audioWorklet;
    this.#worklet = worklet && { addModule: (path, how) => worklet.addModule(codeUrl(path), how), get port() { return worklet.port; } };
    buses.add({ gain: bus, context: this });
    contexts.add(this);
    this.addEventListener("statechange", () => { if (this.state === "closed") contexts.delete(this); });
    if (pressed) this.resume().catch(() => {});
  }
  get destination() { return this.#bus ?? super.destination; }
  get audioWorklet() { return this.#worklet ?? super.audioWorklet; }
  async decodeAudioData(bytes, done, fails) {
    try {
      const buffer = await weighed(await super.decodeAudioData(bytes));
      done?.(buffer);
      return buffer;
    } catch (error) { fails?.(error); throw error; }
  }
};
if (AudioContext && globalThis.AudioNode) {
  for (const name of ["music", "voice"]) Object.defineProperty(globalThis.AudioNode.prototype, name, {
    configurable: true,
    get() { return this.dialled === name; },
    set(is) {
      if (!(this.context instanceof AudioContext)) Object.defineProperty(this, name, { configurable: true, enumerable: true, writable: true, value: is });
      else if (is) dialled(this, name);
    },
  });
}

const NativeAudio = globalThis.Audio;
export const Audio = NativeAudio && function Audio(path) {
  const audio = new NativeAudio();
  audio.crossOrigin = "anonymous";
  audio.preload = "auto";
  if (path !== undefined) audio.src = mediaUrl(path);
  const volume = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "volume");
  let asked = 1, inGraph = false, group = null;
  audio.level = () => volume.set.call(audio, inGraph ? asked : asked * overall() * (group === null ? 1 : levels[group]));
  for (const name of ["music", "voice"]) Object.defineProperty(audio, name, { get: () => group === name, set(is) { if (is) group = name; else if (group === name) group = null; audio.level(); } });
  Object.defineProperty(audio, "group", { get: () => group });
  Object.defineProperty(audio, "volume", { get: () => asked, set(to) { asked = +to; audio.level(); } });
  audio.graphed = () => { inGraph = true; audio.level(); };
  const from = asker();
  audio.addEventListener("error", () => { if (audio.getAttribute("src")) missing(String(path ?? audio.src), from, "the sound did not load"); });
  audio.addEventListener("play", () => players.add(audio));
  for (const type of ["pause", "ended"]) audio.addEventListener(type, () => players.delete(audio));
  audio.level();
  return audio;
};
if (AudioContext) {
  const source = Native.prototype.createMediaElementSource;
  AudioContext.prototype.createMediaElementSource = function (audio) {
    audio.graphed?.();
    const node = source.call(this, audio);
    if (audio.group) dialled(node, audio.group);
    return node;
  };
}

const TOUCHES = { selection: 8, light: 10, soft: 12, rigid: 14, medium: 18, heavy: 32, success: [12, 60, 24], warning: [24, 60, 24], error: [30, 50, 30, 50, 30] };
export function makeHaptic(padInUse, wanted) {
  return function haptic(kind = "medium", hard, sharp) {
    if (!wanted()) return;
    const pattern = typeof kind === "number" ? Math.max(0, Math.min(1000, kind)) : TOUCHES[kind] ?? TOUCHES.medium;
    const pad = padInUse();
    if (pad?.vibrationActuator?.playEffect) {
      const long = Array.isArray(pattern) ? pattern.reduce((a, b) => a + b, 0) : pattern, force = hard ?? Math.min(1, long / 32);
      pad.vibrationActuator.playEffect("dual-rumble", { duration: Math.max(20, long * 2), strongMagnitude: force, weakMagnitude: sharp ?? force }).catch(() => {});
      return;
    }
    if (navigator.vibrate && navigator.userActivation?.hasBeenActive !== false) navigator.vibrate(pattern);
  };
}
