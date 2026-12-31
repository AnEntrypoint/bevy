import test from "node:test";
import assert from "node:assert/strict";
import { makeMoments, secondsOf, beforeOf, KEPT } from "./moments.mjs";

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
  assert.equal(s.moments.record("Ripped it out", 0, 8), null);
  s.moments.record("Too soon", 0, 8);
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

function rolling() {
  let time = 0;
  const timers = [], recorders = [], tracks = [], written = [];
  class Recorder {
    static isTypeSupported(type) { return type === "video/webm"; }
    constructor(stream, options) { this.mimeType = options.mimeType; this.state = "inactive"; recorders.push(this); }
    start() { this.state = "recording"; this.from = time; }
    stop() { this.state = "inactive"; this.ondataavailable({ data: new Blob([String(this.from)]) }); this.onstop(); }
  }
  const canvas = { captureStream: () => { const track = { stopped: false, stop() { this.stopped = true; } }; tracks.push(track); return { getTracks: () => [track] }; } };
  const moments = makeMoments({ source: () => canvas, Recorder, now: () => time, later: (fn, ms) => { const timer = { fn, at: time + ms }; timers.push(timer); return timer; }, cancel: (timer) => { timer.at = Infinity; }, shelf: { read: async () => [], write: async (list) => { written.splice(0, written.length, ...list); } } });
  function passes(seconds) {
    const end = time + seconds * 1000;
    for (;;) {
      const next = timers.filter((t) => t.at <= end).sort((a, b) => a.at - b.at)[0];
      if (next === undefined) break;
      time = next.at;
      next.at = Infinity;
      next.fn();
    }
    time = end;
  }
  const live = () => recorders.filter((r) => r.state === "recording").length;
  const startOf = async (title) => Number(await moments.find(title).clip.text());
  return { moments, recorders, tracks, passes, live, startOf, at: () => time };
}

test("nothing records until a moment asks for the seconds before, then at most two roll and the next one has them", async () => {
  const s = rolling();
  await s.moments.ready;
  assert.equal(s.recorders.length, 0);
  s.moments.record("first", 8, 4);
  assert.equal(s.live(), 2);
  s.passes(100);
  assert.equal(s.live(), 2);
  const asked = s.at();
  s.moments.record("second", 8, 4);
  s.passes(4);
  await tick();
  const lead = asked - await s.startOf("second");
  assert.ok(lead >= 8000 && lead < 16000, "led by " + lead);
  s.passes(50);
  assert.equal(s.live(), 2);
  assert.equal(s.tracks.length, 1);
  assert.equal(s.tracks[0].stopped, false);
});

test("moments that ask for nothing before leave nothing rolling, and the whole stays within thirty seconds asked", async () => {
  const s = rolling();
  s.moments.record("plain", 0, 5);
  assert.equal(s.live(), 1);
  s.passes(5);
  assert.equal(s.live(), 0);
  assert.equal(s.tracks[0].stopped, true);
  assert.equal(beforeOf(25, 10), 20);
  assert.equal(beforeOf(-3, 10), 0);
  assert.equal(beforeOf(9, 30), 0);
});
