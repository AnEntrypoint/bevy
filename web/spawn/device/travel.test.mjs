import { test } from "node:test";
import assert from "node:assert/strict";
import { queryOf, arrives, endedBefore, makeTravel } from "./travel.mjs";

function windowAt(href, { coarse = true, kept = new Map(), discarded = false, state = null, length = 1 } = {}) {
  const heard = {}, went = [];
  const win = {
    location: { href, pathname: new URL(href).pathname, assign: (to) => went.push(to) },
    history: { state, length, back: () => went.push("back"), replaceState(next, _, to) { this.state = next; win.location.href = to; } },
    sessionStorage: { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) },
    document: { wasDiscarded: discarded },
    matchMedia: () => ({ matches: coarse }),
    addEventListener: (type, fn) => (heard[type] ??= []).push(fn),
  };
  return { win, went, fire: (type) => heard[type]?.forEach((fn) => fn({})), kept };
}

test("the words of linkQuery are words of the page's query", () => {
  assert.deepEqual(queryOf("?room=a&linkQuery=level%3D3%26mode%3Dhard&spawn-crossed=1"), { room: "a", level: "3", mode: "hard" });
  assert.deepEqual(queryOf("?k=v"), { k: "v" });
});

test("a phone's page knows that the one before it was shut without leaving", () => {
  const kept = new Map(), first = windowAt("https://a.test/g/", { kept });
  assert.equal(endedBefore(first.win), false);
  assert.equal(endedBefore(windowAt("https://a.test/g/", { kept }).win), true);
  first.fire("pagehide");
  assert.equal(endedBefore(windowAt("https://a.test/g/", { kept }).win), false);
  assert.equal(endedBefore(windowAt("https://a.test/g/", { kept, coarse: false }).win), false);
  assert.equal(endedBefore(windowAt("https://a.test/other/", { discarded: true }).win), true);
});

test("cross goes where the site's map says, once, and back returns only after a crossing", () => {
  let away = 0;
  const portals = () => ({ "@m/g": "https://b.test/g/?room=r", "@m/bad": "javascript:alert(1)" });
  const here = windowAt("https://a.test/");
  const travel = makeTravel({ win: here.win, portals, away: () => away++ });
  for (const name of ["@m/none", "@m/bad", "toString"]) assert.equal(travel.cross(name), null);
  assert.equal(travel.back(), null);
  assert.deepEqual([away, here.went], [4, []]);
  travel.cross("@m/g"); travel.cross("@m/g");
  assert.deepEqual(here.went, ["https://b.test/g/?room=r&spawn-crossed=1"]);
  const there = windowAt(here.went[0], { length: 2 });
  arrives(there.win);
  assert.equal(there.win.location.href, "https://b.test/g/?room=r");
  makeTravel({ win: there.win, portals: () => undefined, away: () => away++ }).back();
  assert.deepEqual([there.went, away], [["back"], 4]);
});
