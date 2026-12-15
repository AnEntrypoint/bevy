# AMD hidden-tab stall rate

Two-page live buy witness, hidden simulation (`?hidden-sim=1`, paced worker clock, no anti-throttling flags), AMD (radeon, rdna-2). Batch: `scripts/amd-hidden-batch.sh`, 30 runs, one gate ticket (`amd-hidden-stall-30`), per-run limit 400 s.

Result: 22 PASS, 8 STALL (27%). Stalled runs: 1, 13, 14, 18, 19, 25, 26, 30. Every stall stopped at the seat claim: the host page does not answer the test driver's evaluate calls, so the lobby never shows the joiner's seat.

Before this batch, the same configuration had one stall in about 14 hidden AMD runs. The earlier 16-run AMD control with the canvas stub on and off showed no stalls. The stub has been removed; its effect on the rate was not measured in this batch.

Stall cause: not established. The stall is in the page's main thread, not the relay (the relay answers; the joiner's frames keep counting until the host stops). Candidates: a blocked surface acquire on the hidden canvas, or the paced background frames starving the main thread on this driver.

Next: a per-run trace of the host main thread during a stall, and a batch with the canvas acquire skipped to measure the effect directly.
