import test from "node:test";
import assert from "node:assert/strict";
import { makeTyping } from "./typing.mjs";

function page() {
  const heard = new Map(), doc = { activeElement: null, focused: true, hasFocus: () => doc.focused, addEventListener: (type, fn) => heard.set(type, fn), body: { append() {} } };
  doc.createElement = () => {
    const on = new Map(), f = { style: {}, value: "", selectionStart: 0, selectionEnd: 0, selectionDirection: "forward", setAttribute() {}, addEventListener: (type, fn) => on.set(type, fn), setSelectionRange(a, b, d = "forward") { f.selectionStart = a; f.selectionEnd = b; f.selectionDirection = d; }, focus() { doc.activeElement = f; }, blur() { if (doc.activeElement !== f) return; doc.activeElement = null; on.get("blur")(); }, fire: (type, event = {}) => on.get(type)({ preventDefault() {}, ...event }) };
    doc.field = f;
    return f;
  };
  return doc;
}
const box = (text, more) => ({ text, textInput: { start: 0, end: 0, focused: false, held: false, tapped: false, quit: false, spot: 0, backward: false, tall: 0, wide: 0, line: 0, span: 0, rows: 1, aim: 0, ...more } });

test("a box a player types in", (t) => {
  const doc = page(), wasListen = globalThis.addEventListener;
  globalThis.document = doc; globalThis.addEventListener = () => {};
  t.after(() => { delete globalThis.document; globalThis.addEventListener = wasListen; });
  const a = box("hey", { start: 3, end: 3 }), b = box("two"), all = [a, b], typing = makeTyping(() => all, (e) => { throw e; });
  typing.settle(0);
  assert.equal(typing.active(), false);

  a.textInput.focused = a.textInput.tapped = true;
  typing.settle(16);
  assert.deepEqual([a.textInput.held, a.textInput.tapped, typing.active(), doc.field.value, doc.field.selectionStart], [true, false, true, "hey", 3]);
  doc.field.value = "heya\n"; doc.field.setSelectionRange(5, 5); doc.field.fire("input");
  assert.deepEqual([a.text, a.textInput.start], ["heya ", 5]);
  a.text = ""; typing.settle(32);
  assert.deepEqual([doc.field.value, a.textInput.held], ["", true]);
  a.text = "abc"; a.textInput.start = 1; a.textInput.end = 2; typing.settle(48);
  assert.deepEqual([doc.field.selectionStart, doc.field.selectionEnd], [1, 2]);

  a.textInput.focused = false; b.textInput.focused = true; typing.settle(64);
  assert.deepEqual([a.textInput.held, b.textInput.held, doc.field.value], [false, true, "two"]);
  doc.field.fire("keydown", { key: "Escape" });
  assert.deepEqual([b.textInput.focused, b.textInput.held, b.textInput.quit, typing.active()], [false, false, true, false]);

  b.textInput.focused = true; typing.settle(80);
  assert.equal(b.textInput.quit, false);
  doc.focused = false; doc.field.blur(); typing.settle(96);
  assert.equal(b.textInput.focused, true);
  doc.focused = true; typing.settle(112);
  assert.equal(typing.active(), true);
  all.pop(); typing.settle(128);
  assert.equal(typing.active(), false);

  a.textInput.wide = 10 + 65536 * 100; a.textInput.tall = 20 + 65536 * 60;
  const touch = { pointerType: "touch", pointerId: 4, clientX: 50, clientY: 50 };
  typing.lands(touch); typing.lifts(touch, 1000);
  assert.equal(doc.activeElement, doc.field);
  a.textInput.focused = a.textInput.tapped = true; typing.settle(1016);
  assert.equal(a.textInput.held, true);
  a.textInput.focused = false; typing.settle(1032);
  typing.lands(touch); typing.lifts(touch, 2000); typing.settle(2100);
  assert.equal(doc.activeElement, doc.field);
  typing.settle(2700);
  assert.equal(doc.activeElement, null);
});
