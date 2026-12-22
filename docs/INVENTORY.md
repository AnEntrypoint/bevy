# Improvement inventory

Ranked by what a viewer sees first, then by measured cost. Every row names its evidence. Costs are ms of main thread per second from the `lag-new-2` profiles of 2026-12-22 (NVIDIA, taken with both GPU browsers running, so read them as a ranking, not as absolute times).

## Seen on screen

1. Fixed: dark band with a stepped edge between the sea and the horizon (cruise on both GPUs, one spot of the plain page). Two causes: the sky took the ground tangent in true kilometres although the camera is scaled into the 6360 km atmosphere, and the limb halo switched on in one step at eye level.
2. Fixed: the yellow band above the horizon in cruise. Below eye level our halo faded where the reference keeps it; it now equals the reference there (`?skyhalo=0` for the old one).
3. LOD transitions switch in one frame. No measurement of popping exists: a cruise capture that diffs consecutive frames around each cut change would rank it.
4. Done: the per-commit terrain check also measures the horizon in the cruise shots (dark notch, rows of saturated sky), and accepted images are named in `scripts/image-baseline.txt`.

## Main thread

5. Done: the sea is one mesh of fixed slots and only changed tiles are written (cruise 32-36 to about 7-8 on both GPUs). What remains, about 6-7, is the per-selection pass over every selected leaf and the land heights.
6. `prepare_cull` 29 in the flight and 34 in turn, half of it the per-chunk reach (`Interval::of`).
7. `prepare_atlas` 11-17 in every scenario: it culls every record for every view each frame.
8. `plan_leaves` 12 in cruise (0.5 in first view, 2 in the flight since the selection lag).
9. Physics on the plain page, 20: the resting body steps every frame.
10. `retire_patches` 5-7 in cruise, linear in live patches (about 1700 live). A tighter allowance for out-of-view shields was measured in two alternating rounds per GPU and changed neither the live count nor the time, so it was dropped.
11. Render schedule overhead (`run` 24-29, `get_component_and_ticks` 10): the number of systems that run each frame on a planet page.

## Garbage collection and size

12. Cruise majors went from 2 to 4 per minute with the overlap fix, because patches are built three times as fast and every job makes promises and message objects; packing jobs and results into one buffer per message is in progress. Each major collection costs V8 work per compiled wasm function: 119,919 functions, 61.5 MB. Fat LTO gave 106,176 functions but no clear gain per collection.
13. Transfer size: the wasm is 61.5 MB, 23.7 MB gzipped, and no gate tracks it. Its 25.2 MB data section is attributed: vegetation 15.3 MB (meshes 12.8; bark and leaf images 2.5, which the browser never reads), terrain textures 1.6, climate 1.57, sky tables 0.66, tree layers 0.42, sea bias 0.39, the rest shaders, strings and type names. Every pump worker holds its own copy in memory. Moving the vegetation and textures into fetched files is in progress.

## Tests and tools

14. The three wall-clock streaming tests starve each other when `planet_lod` tests run in parallel (they pass with `--test-threads=1`; the same on 9dc5177). They need a shared lock.
15. Kaggle T4 comparisons hold only within one run; pump-worker memory is unmeasured.
16. Robustness has no gate: canvas resize, device loss, a WebGPU adapter without timestamp queries.
