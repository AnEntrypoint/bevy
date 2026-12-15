# AMD hidden-tab stall rate

Two-page live buy witness, hidden simulation (`?hidden-sim=1`, paced worker clock, no anti-throttling flags), AMD (radeon, rdna-2). Batch: `scripts/amd-hidden-batch.sh`, 30 runs, one gate ticket (`amd-hidden-stall-30`), per-run limit 400 s.

Result: 22 PASS, 8 STALL (27%). Stalled runs: 1, 13, 14, 18, 19, 25, 26, 30. Every stall stopped at the seat claim: the host page does not answer the test driver's evaluate calls, so the lobby never shows the joiner's seat.

Before this batch, the same configuration had one stall in about 14 hidden AMD runs. The earlier 16-run AMD control with the canvas stub on and off showed no stalls. The stub has been removed; its effect on the rate was not measured in this batch.

Stall cause: not established. The stall is in the page's main thread, not the relay (the relay answers; the joiner's frames keep counting until the host stops). Candidates: a blocked surface acquire on the hidden canvas, or the paced background frames starving the main thread on this driver.

Next: a per-run trace of the host main thread during a stall, and a batch with the canvas acquire skipped to measure the effect directly.


## Result: skip-acquire build (ci/skip-acquire-hidden, 90d3039)

Window `amd-window-8ebfd39`: the trace phase captured on the baseline build (6f8913c), then the 30-run hidden AMD batch on the skip-acquire build. Result: 30 of 30 pass, 0 stalls, about 40 s per run (the earlier build stalled in 8 of 30 runs at 400 s each). Probe and adapter checks passed before the batch: both pages report `amd`.

The skip-acquire build skips the canvas surface acquire and present while the page is hidden (vendor/bevy_render `RENDER_HIDDEN`). The earlier canvas stub is removed; the result above is for the skip-acquire build, not the stub. The witness' buy loop was fixed in the same branch (buys from the shop list at the hero's position, holds the hero there first).

Not yet run: NVIDIA hidden at the same count, and a real hidden tab (headless Chromium here cannot hide a page).

## NVIDIA, same witness (main 153cbea)

Normal and hidden two-page buy witness on NVIDIA, after the warm-up launch fix (a fresh browser gave the first page a null adapter; a warm-up page before it gives both pages nvidia). Both runs pass: both heroes buy item 26 (50 gold) on both pages.

Hidden runs on NVIDIA: 1 of 1. Not yet run: the 30-run hidden count on NVIDIA, and a real hidden tab.


## NVIDIA hidden, 30 runs (gpu-batch-main, main 11ef6a3)

29 of 30 hidden NVIDIA runs pass. Run 7 failed without a main-thread stall: the joiner connected to the relay room but never got a peer-open, so its claim never reached the host (host sent 606 frames to no peer; joiner peers 0). This is a relay peer-connection failure, not the hidden-tab stall; it is tracked separately.
