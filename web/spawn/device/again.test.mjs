import test from "node:test";
import assert from "node:assert/strict";
import { PAUSES, again, losses, notFetched } from "./again.mjs";
import { makeWorker } from "./natives.mjs";

const gone = () => new TypeError("Failed to fetch dynamically imported module: https://x.y/late.js");
const settles = async () => { for (let i = 0; i < 10; i++) await new Promise((done) => setImmediate(done)); };

function threads(t, fails) {
  const made = [], pauses = [], lost = [], faults = [];
  class Native extends EventTarget {
    constructor(url, how) {
      super();
      Object.assign(this, { url, how, got: [], ended: false });
      made.push(this);
      if (made.length <= fails) setImmediate(() => this.dispatchEvent(new Event("error", { cancelable: true })));
    }
    postMessage(data) { this.got.push(data); }
    terminate() { this.ended = true; }
    says(data) { this.dispatchEvent(new MessageEvent("message", { data })); }
  }
  const native = globalThis.Worker, tell = losses.tell;
  globalThis.Worker = Native;
  losses.tell = (what) => lost.push(what);
  t.after(() => { globalThis.Worker = native; losses.tell = tell; });
  const Worker = makeWorker((error, where) => faults.push([String(error), where]), { pause: async (ms) => { pauses.push(ms); } });
  return { Worker, made, pauses, lost, faults };
}

test("a thread whose script did not load is started again and gets what was sent to it", async (t) => {
  const { Worker, made, pauses, lost, faults } = threads(t, 2), heard = [];
  let errors = 0;
  const worker = new Worker("a/thread.js");
  worker.onmessage = (event) => heard.push(event.data);
  worker.onerror = () => { errors++; };
  const bytes = Uint8Array.of(7, 8);
  worker.postMessage({ n: 1, bytes }, [bytes.buffer]);
  await settles();
  worker.postMessage({ n: 2 });
  assert.equal(made.length, 3);
  assert.deepEqual(made.map((one) => one.ended), [true, true, false]);
  assert.deepEqual(made[2].got.map((one) => one.n), [1, 2]);
  assert.deepEqual([...made[2].got[0].bytes], [7, 8]);
  made[2].says({ spawnThread: "ran" });
  made[2].says("done");
  assert.deepEqual([heard, errors, lost, faults, pauses], [["done"], 0, [], [], PAUSES.slice(0, 2)]);
});

test("a thread that never loads is given up after the pauses, and the page is told", async (t) => {
  const { Worker, made, pauses, lost, faults } = threads(t, Infinity);
  let errors = 0;
  new Worker("a/thread.js").onerror = (event) => { errors++; event.preventDefault(); };
  for (let i = 0; i < 40; i++) await settles();
  assert.deepEqual([made.length, errors, pauses], [PAUSES.length + 1, 1, PAUSES]);
  assert.deepEqual(lost, ["a/thread.js"]);
  assert.deepEqual(faults, [["a worker stopped", "a/thread.js"]]);
});

test("a thread that ran and then threw is not started again", async (t) => {
  const { Worker, made, lost, faults } = threads(t, 0);
  new Worker("a/thread.js");
  made[0].says({ spawnThread: "ran" });
  made[0].dispatchEvent(new Event("error"));
  await settles();
  assert.deepEqual([made.length, lost, faults.length], [1, [], 1]);
});

test("a loss inside a thread reaches the page", (t) => {
  const { Worker, made, lost } = threads(t, 0), heard = [];
  new Worker("a/thread.js").onmessage = (event) => heard.push(event.data);
  made[0].says({ spawnThread: "lost", what: "b.js" });
  assert.deepEqual([lost, heard], [["b.js"], []]);
});

test("a file asked late is asked again, and told as lost when it never comes", async (t) => {
  const tell = losses.tell, lost = [], pauses = [], its = { pause: async (ms) => { pauses.push(ms); } };
  losses.tell = (what) => lost.push(what);
  t.after(() => { losses.tell = tell; });
  let asked = 0;
  assert.equal(await again(async () => { if (++asked < 3) throw gone(); return "here"; }, "late.js", its), "here");
  assert.deepEqual([asked, pauses, lost], [3, PAUSES.slice(0, 2), []]);
  await assert.rejects(again(async () => { throw gone(); }, "never.js", its), TypeError);
  assert.deepEqual(lost, ["never.js"]);
  await assert.rejects(again(async () => { throw new TypeError("x is not a function"); }, "bad.js", its), /not a function/);
  assert.deepEqual([lost, notFetched(new Error("Failed to fetch"))], [["never.js"], false]);
});
