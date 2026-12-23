import assert from "node:assert/strict";
import test from "node:test";
import { readYaml, YamlError } from "./yaml.mjs";

const is = (text, value) => assert.deepEqual(readYaml(text, "a.yml").value, value);

test("things, flow maps, lists and comments", () => {
  is("# head\nyou:\n  per: player\n  walk: {}\n  motion/move: { a: .9, b: 0x7f, c: -1e3 }\n  at: [1, 0, .5, 0] # here\n\nmy rock:\n  size: [.6,1.8,\n    .6]\n", { you: { per: "player", walk: {}, "motion/move": { a: 0.9, b: 127, c: -1000 }, at: [1, 0, 0.5, 0] }, "my rock": { size: [0.6, 1.8, 0.6] } });
  is("", null); is("# only this\n", null);
  is("a:\n\n  b/c:\n    d: x-y.mp3\n    e: 1\n", { a: { "b/c": { d: "x-y.mp3", e: 1 } } });
  is("tools: [lib/land, later pad, a]\n", { tools: ["lib/land", "later pad", "a"] });
});

test("quotes, block text and block lists", () => {
  is("a: \"x\\n\\u0041 # no\"\nb: 'it''s'\nc: |\n  one\n   two\n\n  three\nd: >-\n  p\n  q\n\n  r\ne:\n- 1\n- k: 2\n  l: [3]\n- - 4\n  - 5\nf: \"\"\n", { a: "x\nA # no", b: "it's", c: "one\n two\n\nthree\n", d: "p q\nr", e: [1, { k: 2, l: [3] }, [4, 5]], f: "" });
  is("a: cdn/x.png?y=1\nb: http://x/y\nc: 12px\nd: a plain\n  text on\n", { a: "cdn/x.png?y=1", b: "http://x/y", c: "12px", d: "a plain text on" });
  is("a: {b: true, c: null, d: ~, \"e f\": no}", { a: { b: true, c: null, d: null, "e f": "no" } });
});

test("a line is known for each key, and what is wrong is said by its line", () => {
  assert.equal(readYaml("a:\n  b: 1\n  c: { d: 2 }\n", "a.yml").line("a", "c", "d"), 3);
  for (const [text, line] of [["a: 1\na: 2\n", 2], ["a: [1, 2\n", 2], ["a:\n  b: 1\n    c: 2\n", 3], ["a:\n\tb: 1\n", 2], ["a: *b\n", 1], ["just words\nmore: 1\n", 2], ["a: b: c\n", 1], ["a: {b: 1} c\n", 1]])
    assert.throws(() => readYaml(text, "a.yml"), (e) => e instanceof YamlError && e.message.startsWith(`a.yml:${line}:`), JSON.stringify(text));
});
