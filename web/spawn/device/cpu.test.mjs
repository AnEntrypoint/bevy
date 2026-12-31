import assert from "node:assert/strict";
import test from "node:test";
import { cpu, sources } from "./cpu.mjs";

test("arc gives the dash length of one rounded corner as Spawn's library build without C gave it", () => {
  const { arc } = cpu("./arc.c")();
  for (const [across, down, seen] of [[28, 28, 43.91125], [38, 38, 59.59383], [48, 18, 54.43182], [18, 23, 32.11356], [38, 3, 38.36066]]) assert.ok(Math.abs(arc(across, down) - seen) < seen * 0.008, `${across} by ${down}: ${arc(across, down)} against ${seen}`);
  for (const [across, down] of [[-2, 20], [-10, -10], [0, 5]]) assert.equal(arc(across, down), 0);
  assert.deepEqual(sources, ["boxes/arc.c"]);
  assert.throws(() => cpu("./pose.c"), /no replacement/);
});
