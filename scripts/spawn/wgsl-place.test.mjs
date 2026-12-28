import assert from "node:assert/strict";
import test from "node:test";
import { analyse, parse } from "./ast.mjs";
import { threadModule } from "./rewrite.mjs";

test("a file bevy brings itself carries the .wgsl that a game asks of its functions", () => {
  const text = "export function a(x) { return x; }\nexport const b = (x) => x;\n", ast = parse(text, "x.js", []), [a, b] = ast.body;
  const world = { module: () => ({ text, ast, comments: [], scopes: analyse(ast) }), origin: () => "ours", resolve: () => null };
  const made = threadModule({ world, path: "x.js", names: {}, out: (p) => p, report: [], provider: "", wgsl: [["a", "`A`", { kind: "function", statement: a }], ["b", "`B`", { kind: "const", statement: b }]] });
  const run = new Function(made.replaceAll("export ", "") + ";return [a.wgsl, b.wgsl];");
  assert.deepEqual(run(), ["A", "B"]);
});
