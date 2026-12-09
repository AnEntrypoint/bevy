# Known gaps

## Lobby and HUD click witness (scripts/game-click-witness.cjs)

Red on the last three gate runs: click-sw4 (ticket 001796795620720 push, run bevy-click-sw4), click-sw5 (ticket 001796798036761), click-sw6. Results: /workspace/tmp/bevy/next/click-sw4.gate.out, click-sw5.gate.out, click-sw6.gate.out; per-step data in /workspace/tmp/bevy/next/game-click-sw/click-witness.json and move-trace.json.

Failures, with the causes established so far:

1. The click did not select the hero alone. click-sw5: "none" (the witness picked a structure as its hero; fixed in the witness, but the fix is not in d4b4ecc8). click-sw6: it selected unit 139 instead. Cause: the witness clicks the screen point of its hero (the highest-hit-point mobile unit), and the page selects the nearest owned mobile unit within its pick radius; wave units stacked on the hero's point are nearer. Open: the witness needs a point the hero owns alone, or a pick that accepts the hero by id.

2. Units not drawn at their position. click-sw5: 5 and 267. click-sw6: 131, 137, 145. Cause: the witness samples the drawn colour at each unit's predicted point after the move; units stacked on one point overdraw each other, so the sampled colour is another unit's or the terrain. Open: the sample needs to skip units whose point another unit covers.

3. No ordered unit arrived at the target. click-sw5: unit 0 (a base tree, stalled). click-sw6: the hero did not reach the snapped target inside the 60 s deadline. Cause: under software WebGPU the page runs slowly (the tick advanced about 6 ticks in 120 frames at the start), and the deadline is wall-clock time, not simulation time. Open: the deadline must count simulation ticks, or the arrival check must wait for the tick count.

Units that do move in the live page (creeps and heroes) pile up in the corridor between x=85 and x=105 when many of them are ordered to one point; that is expected behaviour of the clearance rule and is why the witness orders one unit.

Status: the click witness is not a passing witness of the lobby and HUD. The fill-with-bots, remove-bot and start steps of the same run passed.
