import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { open, pass } from "./game/pages.mjs";

const root = fileURLToPath(new URL("../../../../", import.meta.url)), cache = join(root, "target/spawn-library");
const engine = [join(root, "web/spawn/engine"), join(root, "target/spawn-engine/engine")].find((dir) => existsSync(join(dir, "spawn_bg.wasm")));
const isCached = existsSync(cache) && readdirSync(cache).some((name) => existsSync(join(cache, name, ".names.json")));
const skip = !isCached ? "no library cache in target/spawn-library" : engine === undefined ? "no engine wasm in web/spawn/engine" : false;

const near = (value, wanted, within, what) => assert.ok(Math.abs(value - wanted) <= within, what + ": " + value + ", wanted " + wanted + " within " + within);
const isAwake = (thing) => thing.physics?.awake !== undefined;
const isGone = (thing) => thing.at === undefined;

test("a converted game breaks, floats, joins, digs and hands over between two pages", { skip }, async (t) => {
  mkdirSync(join(root, "target"), { recursive: true });
  const site = mkdtempSync(join(root, "target/physics-game-"));
  after(() => rmSync(site, { recursive: true, force: true }));
  const { convert } = await import("../../../../scripts/spawn/convert.mjs");
  const { gaps } = await convert(join(root, "scripts/spawn/fixtures/physics"), site, { offline: true, "without-engine": true });
  writeFileSync(join(site, "package.json"), '{"type":"module"}');
  await t.test("every line of it is carried over", () => assert.deepEqual(gaps, []));

  const enter = async (name, room) => { const page = await open(name, { site, engine, room }); page.yard = await page.from("yard.js"); page.thing = (key) => page.named("scene.yml/" + key); return page; };
  const act = (page, does) => page.yard.acts.push(does);
  const host = await enter("host");
  const { ball, roller, digger, lander, pane, urn, log, anvil, door, bob, crate, weld, lamp } = new Proxy({}, { get: (_, key) => host.thing(key) });
  await pass([host], 8);

  await t.test("bodies rest on the land, roll down it and lie on what is drawn", () => {
    near(ball.at.y, 0.5, 0.02, "the ball on the land");
    near(lander.at.y, 2, 0.02, "the box on the slab");
    assert.ok(roller.at.x < 24, "the roller left the slope: " + roller.at.x);
    assert.ok(!isAwake(ball) && !isAwake(lander));
    assert.ok(host.yard.tally.tally.land > 0);
  });
  await t.test("a blow past its toughness breaks a thing into pieces", () => {
    const pieces = host.all("physics/piece");
    assert.ok(isGone(pane) && pieces.length >= 2);
    assert.equal(host.yard.tally.tally.breaks, 1);
    assert.equal(host.yard.tally.tally.pieces, pieces.length);
    for (const piece of pieces) assert.ok(piece.at.y > 0 && piece.at.y < 1, "a piece lies on the land: " + piece.at.y);
  });
  await t.test("half the water's weight floats half under, five times sinks", () => {
    near(log.at.y, -0.5, 0.1, "the log");
    near(anvil.at.y, -3.5, 0.02, "the anvil");
  });
  await t.test("joints hold, turn and snap", async () => {
    near(Math.hypot(door.at.x - 0.15, door.at.z - 12), 0.55, 0.02, "the door from its hinge");
    near(door.at.y, 1.5, 0.02, "the door's height");
    near(Math.abs(door.physics.awake.angularVelocity.y), 1, 0.05, "the motor's speed");
    let far = 0;
    await pass([host], 2, () => { far = Math.max(far, Math.hypot(bob.at.x - 4, bob.at.y - 6, bob.at.z - 12)); return false; });
    near(far, 2, 0.03, "the rope");
    assert.ok(isGone(weld) && crate.at.y < 1, "the crate hangs on what is too weak for it");
    near(lamp.at.y, 5.2, 0.02, "the lamp");
  });
  await t.test("a ray meets bodies, solids and the land", async () => {
    const met = [], within = [];
    act(host, ({ raycast, inside }) => { within.push(...inside([1, 0, 0.5, -12])); for (const x of [0, 12, 20]) { const hit = raycast([1, x, 8, -12], [0, -1, 0], 20); met.push([hit?.thing, hit?.distance]); } });
    await pass([host], 0.1);
    assert.deepEqual(met.map(([thing]) => thing), [ball, lander, null]);
    assert.deepEqual(within, [ball]);
    met.forEach(([, far], k) => near(far, [7, 5.5, 8][k], 0.03, "ray " + k));
  });

  const guest = await enter("guest", new URL(host.net.invite()).searchParams.get("room")), both = [host, guest];
  const wait = async (seconds, done, what) => assert.ok(await pass(both, seconds, done), what);
  await wait(5, () => both.every((page) => page.all("player").length === 2) && host.owns(ball) && !guest.owns(guest.thing("ball")), "the guest is in the host's room");
  await pass(both, 1);
  const its = Object.fromEntries(["ball", "digger", "urn"].map((key) => [key, guest.thing(key)]));

  await t.test("what a guest pushes is the guest's, with what it runs into, until it rests", async () => {
    assert.ok(host.owns(ball) && !guest.owns(its.ball));
    act(guest, ({ applyImpulse }) => applyImpulse(its.ball, [1500, 0, 0]));
    await wait(2, () => guest.owns(its.ball) && !host.owns(ball) && ball.at.x > 1, "the ball goes over to the guest and moves on both pages");
    await wait(4, () => guest.owns(its.digger) && its.digger.at.x > 6.05, "the box it runs into goes with it");
    await wait(8, () => !isAwake(ball) && !isAwake(digger) && host.owns(ball) && host.owns(digger), "both rest and are the host's again");
    for (const [one, other, x] of [[ball, its.ball, 5.12], [digger, its.digger, 6.15]]) { near(one.at.x, x, 0.1, "as one page alone moves it"); for (const k of ["x", "y", "z"]) near(one.at[k], other.at[k], 0.01, "the same on both pages"); }
  });
  await t.test("what a guest breaks breaks once, on both pages", async () => {
    const was = host.all("physics/piece").length, { breaks } = host.yard.tally.tally;
    act(guest, ({ shatter }) => shatter(its.urn, [4, 0.5, 0], 3));
    await wait(3, () => isGone(urn) && isGone(its.urn), "the urn ends on both pages");
    await pass(both, 1);
    assert.equal(host.all("physics/piece").length, was + 3);
    assert.equal(guest.all("physics/piece").length, was + 3);
    assert.equal(host.yard.tally.tally.breaks, breaks + 1);
    assert.equal(guest.yard.tally.tally.breaks, breaks + 1);
  });
  await t.test("what lies where a guest digs falls in", async () => {
    act(guest, ({ change }) => change(1, 6, 0, -12, 4, null, true));
    await wait(10, () => digger.at.y < -0.8 && its.digger.at.y < -0.8 && !isAwake(digger), "the box falls into the hole on both pages");
    assert.ok(digger.at.y > -1.7, "and lies on its ground: " + digger.at.y);
  });
  await t.test("no page had a fault", () => assert.deepEqual(both.flatMap((page) => page.faults), []));
});
