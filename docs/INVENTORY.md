# Improvement inventory

Ranked by what a viewer sees first, then by measured cost. Every row names its evidence. Costs are ms of main thread per second from the `lag-new-2` profiles of 2026-12-22 (NVIDIA, taken with both GPU browsers running, so read them as a ranking, not as absolute times).

## Seen on screen

1. Fixed: dark band with a stepped edge between the sea and the horizon (cruise on both GPUs, one spot of the plain page). Two causes: the sky took the ground tangent in true kilometres although the camera is scaled into the 6360 km atmosphere, and the limb halo switched on in one step at eye level.
2. Fixed: the yellow band above the horizon in cruise. Below eye level our halo faded where the reference keeps it; it now equals the reference there (`?skyhalo=0` for the old one).
3. LOD popping, measured (`cruise_switch_sizes_in_pixels`, 10 s of cruise at 60 m): 160 patches in view jump by more than 1 px when they refine, 131 by more than 2, 61 by more than 4, the largest 12 px; no coarsening is in view. A geomorph from the parent surface is being built.
4. Done: the per-commit terrain check also measures the horizon in the cruise shots (dark notch, rows of saturated sky), and accepted images are named in `scripts/image-baseline.txt`.

## Main thread

5. Done: the sea is one mesh of fixed slots and only changed tiles are written (cruise 32-36 to about 7-8 on both GPUs). What remains, about 6-7, is the per-selection pass over every selected leaf and the land heights.
6. Done: `prepare_cull` 24-35 to 8-11 ms/s in the flight and turn (17-19 for turn on AMD): one flat row per chunk settles most chunks, and the order sorts packed keys only when the eye moved enough.
7. `prepare_atlas` 11-17 in every scenario: it culls every record for every view each frame.
8. `plan_leaves` 12 in cruise (0.5 in first view, 2 in the flight since the selection lag).
9. Physics on the plain page, 20: the resting body steps every frame.
10. `retire_patches` 5-7 in cruise, linear in live patches (about 1700 live). A tighter allowance for out-of-view shields was measured in two alternating rounds per GPU and changed neither the live count nor the time, so it was dropped.
11. Render schedule overhead (`run` 24-29, `get_component_and_ticks` 10): the number of systems that run each frame on a planet page.

## Garbage collection and size

12. Fixed: cruise majors had gone from 2 to 4 per minute with the overlap fix (patches built three times as fast, each job with its own promises and messages); jobs and results are packed now and the count is back. Still open: each major collection costs V8 work per compiled wasm function: 119,919 functions, 61.5 MB. Fat LTO gave 106,176 functions but no clear gain per collection.
13. Transfer size: the wasm is 44.8 MB (was 61.5) since the tree meshes and terrain textures became two fetched files (14.4 MB), and the renderer process uses about 120 MB less. CI checks the gzipped size of every shipped file against `scripts/wasm-size-budget.json`. Left: climate, sky tables, tree layers and sea bias (3 MB) are still in the data section of every worker.

## Tests and tools

14. The three wall-clock streaming tests starve each other when `planet_lod` tests run in parallel (they pass with `--test-threads=1`; the same on 9dc5177). They need a shared lock.
15. Kaggle T4 comparisons hold only within one run; pump-worker memory is unmeasured.
16. Robustness has no gate: canvas resize, device loss, a WebGPU adapter without timestamp queries.
