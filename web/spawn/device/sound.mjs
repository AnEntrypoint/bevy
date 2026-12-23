import { mediaUrl, codeUrl } from "./site.mjs";

const levels = { all: 1, music: 1, voice: 1 }, buses = new Set(), dials = new Set(), players = new Set(), contexts = new Set();
const near = (param, to, context) => param.setTargetAtTime(to, context.currentTime, 0.03);
export function setLevels(said) {
  Object.assign(levels, said);
  for (const { gain, context } of buses) near(gain.gain, levels.all, context);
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
  if (node.dialled === name) return;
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

const Native = globalThis.AudioContext ?? globalThis.webkitAudioContext;
export const AudioContext = Native && class AudioContext extends Native {
  #bus; #worklet;
  constructor(options) {
    super(options);
    const speaker = super.destination, bus = super.createGain();
    bus.gain.value = levels.all;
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
  createGain() {
    const node = super.createGain();
    for (const name of ["music", "voice"]) Object.defineProperty(node, name, { configurable: true, get: () => node.dialled === name, set(is) { if (is) dialled(node, name); } });
    return node;
  }
};

const NativeAudio = globalThis.Audio;
export const Audio = NativeAudio && function Audio(path) {
  const audio = new NativeAudio();
  audio.crossOrigin = "anonymous";
  audio.preload = "auto";
  if (path !== undefined) audio.src = mediaUrl(path);
  const volume = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "volume");
  let asked = 1, inGraph = false;
  audio.level = () => volume.set.call(audio, inGraph ? asked : asked * levels.all);
  Object.defineProperty(audio, "volume", { get: () => asked, set(to) { asked = +to; audio.level(); } });
  audio.graphed = () => { inGraph = true; audio.level(); };
  audio.addEventListener("play", () => players.add(audio));
  for (const type of ["pause", "ended"]) audio.addEventListener(type, () => players.delete(audio));
  audio.level();
  return audio;
};
if (AudioContext) {
  const source = Native.prototype.createMediaElementSource;
  AudioContext.prototype.createMediaElementSource = function (audio) { audio.graphed?.(); return source.call(this, audio); };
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
