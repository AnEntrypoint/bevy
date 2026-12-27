import test from "node:test";
import assert from "node:assert/strict";
import { makeMoments, secondsOf, KEPT } from "./moments.mjs";

const tick = () => new Promise((done) => setImmediate(done));

function setup({ held = [] } = {}) {
  const timers = [], recorders = [], tracks = [];
  let written = null;
  class Recorder {
    static isTypeSupported(type) { return type === "video/webm"; }
    constructor(stream, options) { this.options = options; this.mimeType = options.mimeType; this.state = "inactive"; recorders.push(this); }
    start() { this.state = "recording"; }
    stop() { this.state = "inactive"; this.ondataavailable({ data: new Blob(["clip"]) }); this.onstop(); }
  }
  const canvas = { captureStream: () => { const track = { stopped: false, stop() { this.stopped = true; } }; tracks.push(track); return { getTracks: () => [track] }; } };
  const moments = makeMoments({ source: () => canvas, Recorder, later: (fn, ms) => timers.push({ fn, ms }), shelf: { read: async () => held, write: async (list) => { written = list; } } });
  return { moments, timers, recorders, tracks, get written() { return written; } };
}

test("a moment is a clip of the screen for its seconds, kept by its title, one at a time", async () => {
  const s = setup();
  assert.equal(s.moments.record("Ripped it out", 3, 8), null);
  s.moments.record("Too soon", 3, 8);
  assert.equal(s.recorders.length, 1);
  assert.equal(s.timers[0].ms, 8000);
  s.timers[0].fn();
  await tick();
  assert.equal(s.tracks[0].stopped, true);
  assert.equal(s.moments.find("Ripped it out").clip.type, "video/webm");
  assert.equal(s.written.length, 1);
  s.moments.record("Next", 1, 0);
  assert.equal(s.timers[1].ms, 3000);
});

test("only the newest moments are kept, after those kept before", async () => {
  const s = setup({ held: Array.from({ length: KEPT }, (_, at) => ({ title: "old " + at, clip: null })) });
  await s.moments.ready;
  s.moments.record("new", 0, 5);
  s.timers[0].fn();
  await tick();
  assert.deepEqual([s.moments.list().length, s.moments.list()[0].title, s.moments.list().at(-1).title], [KEPT, "old 1", "new"]);
});

test("a screen that cannot be recorded keeps nothing", () => {
  const moments = makeMoments({ source: () => null, Recorder: undefined, shelf: { read: async () => [], write: async () => {} } });
  assert.equal(moments.record("x", 1, 2), null);
  assert.equal(secondsOf(99), 30);
});
