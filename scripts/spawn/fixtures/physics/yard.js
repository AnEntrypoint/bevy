import { applyImpulse, broken, contacts, shatter } from "lib/physics";
import { liquid } from "lib/physics/liquid";
import { change } from "lib/land";
import { raycast, inside } from "lib/ray";

const LEVEL = -.5;
liquid((space, x, y, z) => space === 1 && Math.abs(x + 20) < 6 && Math.abs(z) < 6 && y > -4 ? LEVEL - y : -Infinity);

export const tally = spawn({ tally: {} });
export const acts = [];

export function step() {
  for (const c of contacts) { tally.tally.touches += 1; if (c.a === null) tally.tally.land += 1; }
  for (const b of broken) { tally.tally.breaks += 1; tally.tally.pieces += b.pieces.length; }
  for (const t of having("motion/move", "player")) if (t.player === me) while (acts.length) acts.shift()({ mine: t, applyImpulse, shatter, change, raycast, inside });
}
