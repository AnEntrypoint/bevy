import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createRequire } from "node:module";

const { usesSound, verdict } = createRequire(import.meta.url)("./audible.cjs");
const run = (count, level, state = "running", rate = 1) => Array.from({ length: count }, (_, at) => ({ level, media: 0, states: [state], clock: state === "running" ? at * 0.5 * rate : null, wall: at * 0.5 }));
const band = { continuous: ["program"], triggered: [] };
const judged = (more) => verdict({ declared: band, revealed: true, before: run(4, 0, "suspended"), after: run(20, 0.05), ...more });

test("a game that plays a band passes when it is heard", () => assert.equal(judged({}).code, 0));
test("a game that declares continuous sound fails when silent", () => assert.equal(judged({ after: run(20, 0) }).code, 2));
test("a context that never runs after input fails", () => assert.equal(judged({ declared: { continuous: [], triggered: ["own"] }, after: run(20, 0, "suspended") }).code, 2));
test("silence with only triggered sound is not judged", () => assert.equal(judged({ declared: { continuous: [], triggered: ["shot"] }, after: run(20, 0) }).code, 3));
test("an audio clock behind real time fails although the graph holds a signal", () => assert.equal(judged({ after: run(20, 0.05, "running", 0.5) }).code, 2));
test("one touch tap that leaves the game silent fails", () => assert.equal(judged({ touched: run(30, 0, "suspended") }).code, 2));
test("a tap need not start what one click did not start", () => assert.equal(judged({ after: [...run(20, 0), ...run(20, 0.05)], touched: run(30, 0) }).code, 0));
test("a tap that stays silent where one click was enough fails", () => assert.equal(judged({ touched: run(30, 0) }).code, 2));
test("a sound file that did not come fails", () => assert.equal(judged({ missing: ["404 http://site/media/a.mp3"] }).code, 2));

test("a sound program or sound the site lacks fails although other sound is heard", () => {
  assert.equal(judged({ said: ["a.program.js: the site has no script a.program.js Error: at x"] }).code, 2);
  assert.equal(judged({ said: ["/cdn/a.mp3: /cdn/a.mp3: the sound is not on this site Error: at x"] }).code, 2);
  assert.equal(judged({ said: ["the model 'cdn/a.glb' is not drawn: it is not on this site"] }).code, 0);
});

test("what a converted site declares is read from its game files", () => {
  const site = mkdtempSync(join(tmpdir(), "audible-"));
  try {
    mkdirSync(join(site, "game", "world"), { recursive: true });
    writeFileSync(join(site, "game", "world", "a.js"), 'ctx.spawn("r", { audio: { kind: "program", script: s } }); ctx.playSound(ref);');
    assert.deepEqual(usesSound(site), { continuous: ["program"], triggered: ["shot"] });
  } finally {
    rmSync(site, { recursive: true, force: true });
  }
});
