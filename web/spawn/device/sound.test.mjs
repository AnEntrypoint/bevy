import { test } from "node:test";
import assert from "node:assert/strict";

const wired = [];
class Node {
  constructor(context) { this.context = context; this.to = []; }
  connect(to) { this.to.push(to); wired.push([this, to]); return to; }
  disconnect() { this.to.length = 0; }
}
class Gain extends Node {
  constructor(context, how = {}) {
    super(context);
    this.gain = { value: how.gain ?? 1, setTargetAtTime(to) { this.value = to; } };
  }
}
class Context {
  state = "running"; currentTime = 0;
  get destination() { return (this.speaker ??= new Node(this)); }
  createGain() { return new Gain(this); }
  createMediaElementSource() { return new Node(this); }
  addEventListener() {}
}
class Element {
  constructor() { this.heard = {}; }
  set volume(v) { this.real = v; }
  get volume() { return this.real; }
  addEventListener(type, fn) { this.heard[type] = fn; }
}
const kept = new Map([["spawn-mute", "1"]]);
Object.assign(globalThis, {
  AudioContext: Context, AudioNode: Node, GainNode: Gain, HTMLMediaElement: Element, Audio: Element,
  localStorage: { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) },
});
const { AudioContext, Audio, setLevels, setMuted, isMuted } = await import("./sound.mjs");

test("one mute silences both kinds of sound and is kept", () => {
  assert.equal(isMuted(), true);
  const context = new AudioContext(), audio = new Audio();
  assert.deepEqual([context.destination.gain.value, audio.real], [0, 0]);
  audio.heard.play();
  setMuted(false);
  assert.deepEqual([context.destination.gain.value, audio.real, kept.has("spawn-mute")], [1, 1, false]);
  setMuted(true);
  assert.deepEqual([context.destination.gain.value, audio.real, kept.get("spawn-mute")], [0, 0, "1"]);
  setMuted(false);
});

test("the music and voice volumes reach nodes and elements however they are made", () => {
  setLevels({ all: 0.5, music: 0.4, voice: 0.2 });
  const context = new AudioContext(), out = context.destination;
  for (const node of [context.createGain(), new Gain(context), new Node(context)]) {
    node.music = true;
    node.voice = true;
    assert.deepEqual([node.music, node.voice], [true, false]);
    node.connect(out);
    const [, dial] = wired.findLast(([from]) => from === node);
    assert.equal(dial.gain.value, 0.4);
    assert.deepEqual([dial.to.at(-1), node.to.length], [out, 1]);
  }
  const audio = new Audio();
  audio.volume = 0.5;
  audio.voice = true;
  assert.deepEqual([audio.volume, audio.real], [0.5, 0.5 * 0.5 * 0.2]);
  const source = context.createMediaElementSource(audio);
  assert.deepEqual([audio.real, source.voice], [0.5, true]);
  const other = new Node({});
  other.music = "mine";
  assert.equal(other.music, "mine");
});
