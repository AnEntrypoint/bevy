import test from "node:test";
import assert from "node:assert/strict";
import { check, listed } from "./check.mjs";

const unrot = (text) => text.replace(/[a-z]/g, (c) => String.fromCharCode(((c.charCodeAt(0) - 97 + 13) % 26) + 97));

test("ordinary words pass as they are, also those that hold a listed one inside", async () => {
  for (const said of ["", "Hello, world!", "Scunthorpe spices and cumin", "I passed the class as planned", "a shiitake mushroom", "score 455 to 1337", "{\"name\":\"Mossy Fox\"}", "Dick Turpin rode on", "go diesel"]) assert.equal(await check(said), said, said);
});

test("a listed word is refused however it is dressed up", async () => {
  const word = unrot("shpx"), other = unrot("fuvg");
  for (const said of [word, word.toUpperCase() + "!", "you " + word + "ing", [...word].join(" "), [...word].join("."), word[0] + word[1].repeat(5) + word.slice(2), other.replace("i", "1"), "$" + other.slice(1), word.replace("u", "u\u0301"), word.slice(0, 2) + "\u200b" + word.slice(2), unrot("xvyy lbhefrys") + " now"]) assert.equal(await check(said), "…", said);
  assert.equal(listed("yourself kill"), false);
});

test("the browser's own model, when it is there, may refuse what the list lets pass", async (t) => {
  let asked = 0, closed = 0, answer = "false";
  globalThis.LanguageModel = { availability: async () => "available", create: async () => ({ prompt: async () => { asked += 1; return answer; }, destroy: () => { closed += 1; } }) };
  t.after(() => { delete globalThis.LanguageModel; });
  assert.equal(await check("something sly"), "…");
  assert.equal(await check("something sly"), "…");
  assert.deepEqual([asked, closed], [1, 1]);
  answer = "true";
  assert.equal(await check("something kind"), "something kind");
  globalThis.LanguageModel = { availability: async () => "downloadable", create: async () => { throw new Error("not asked"); } };
  assert.equal(await check("another thing"), "another thing");
  globalThis.LanguageModel = { availability: async () => { throw new Error("broken"); } };
  assert.equal(await check("one more"), "one more");
});
