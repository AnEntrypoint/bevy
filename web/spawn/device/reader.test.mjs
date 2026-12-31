import { test } from "node:test";
import assert from "node:assert/strict";
import { makeReader } from "./reader.mjs";

function page() {
  const node = (tag) => {
    const is = { tag, children: [], attributes: {}, heard: {}, textContent: "", value: "",
      getAttribute: (n) => is.attributes[n] ?? null, setAttribute: (n, v) => { is.attributes[n] = v; }, removeAttribute: (n) => { delete is.attributes[n]; },
      append: (child) => { child.parent = is; is.children.push(child); }, remove: () => { is.parent.children.splice(is.parent.children.indexOf(is), 1); },
      addEventListener: (type, fn) => { is.heard[type] = fn; } };
    return is;
  };
  const body = node("body");
  return { body, createElement: node, getElementById: () => null };
}

test("a box told to a screen reader is mirrored as text or a slider and goes with its thing", () => {
  const doc = page(), score = { text: "3 coins", screenReader: { live: true } }, dial = { screenReader: { label: "Volume", max: 10, step: 1, value: 4 } };
  let all = [score, dial, { text: "silent" }];
  const reader = makeReader(() => all, assert.fail, doc);
  reader.settle(1000);
  const [holder] = doc.body.children, [said, slider] = holder.children;
  assert.deepEqual([holder.children.length, said.tag, said.textContent, said.attributes["aria-live"]], [2, "p", "3 coins", "polite"]);
  assert.deepEqual([slider.tag, slider.type, slider.value, slider.attributes.max, slider.attributes["aria-label"]], ["input", "range", "4", "10", "Volume"]);
  slider.value = "7"; slider.heard.input();
  assert.equal(dial.screenReader.value, 7);
  score.text = "4 coins";
  reader.settle(1100);
  assert.equal(said.textContent, "3 coins");
  all = [score];
  reader.settle(1300);
  assert.deepEqual([holder.children.length, said.textContent], [1, "4 coins"]);
});
