import assert from "node:assert/strict";
import { test } from "node:test";
import { unmixed } from "./unmixed.mjs";

test("an or over an and is written with its brackets, which the shader language asks for", () => {
  assert.equal(unmixed("let floor = p.y < -3.94 || east && p.z < 61.68 && p.y < (-3.72 + .78 * (61.57 - p.z));"), "let floor = p.y < -3.94 || (east && p.z < 61.68 && p.y < (-3.72 + .78 * (61.57 - p.z)));");
  assert.equal(unmixed("if (a && b || c && d) { x = 1; }"), "if ((a && b) || (c && d)) { x = 1; }");
  assert.equal(unmixed("if a || b && f(c, d || e && g) { return h && i || j; }"), "if a || (b && f(c, d || (e && g))) { return (h && i) || j; }");
  assert.equal(unmixed("let k = v[i] && w[j || m && n] || o; // p || q && r\n"), "let k = (v[i] && w[j || (m && n)]) || o; // p || q && r\n");
});

test("what already says its order stays as it is", () => {
  for (const said of ["let a = (b && c) || d;", "let a = b && (c || d);", "let a = b && c && d;", "let a = b || c; let e = f && g;", "f(a || b, c && d)", "let n = 1;"]) assert.equal(unmixed(said), said);
});
