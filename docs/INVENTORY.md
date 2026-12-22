# Improvement inventory

Ranked by what a viewer sees first, then by measured cost. Every row names its evidence. Costs are ms of main thread per second from the `lag-new-2` profiles of 2026-12-22 (NVIDIA, taken with both GPU browsers running, so read them as a ranking, not as absolute times).

## Seen on screen

1. Fixed: dark band with a stepped edge between the sea and the horizon (cruise on both GPUs, one spot of the plain page). Two causes: the sky took the ground tangent in true kilometres although the camera is scaled into the 6360 km atmosphere, and the limb halo switched on in one step at eye level.
2. Fixed: the yellow band above the horizon in cruise. Below eye level our halo faded where the reference keeps it; it now equals the reference there (`?skyhalo=0` for the old one).
3. Done: LOD popping. A refining patch starts on its parent's surface and eases to its own in 0.5 s (`?lodmorph=0` for the old jump). Before, 131 patches jumped by more than 2 px in 10 s of cruise, the largest by 12 px; on screen, frames where more than 100 of 11,520 cells jump went from 4-5 to 0 (NVIDIA) and 60-66 to 21-28 (AMD) in 25 s. Then, for what still jumped on AMD: a slow frame moved the morph by a big share, so it now moves at most one short step per frame (to be confirmed by the next pop count).
   Also fixed: the cruise camera flew under the sea for about 7 of every 20 s, which showed as whole-screen jumps (5,500 to 7,200 of 11,520 cells in one frame; now about 200 at most on both GPUs).
4. Done: the per-commit terrain check also measures the horizon in the cruise shots (dark notch, rows of saturated sky), and accepted images are named in `scripts/image-baseline.txt`.

## The live game (handed over by oscraft, 2026-12-22)

17. Written, in verification: the live game draws the 3D scene with the unit models its packs name (279, fetched on demand). Left: the models hold a still pose, because skeletal animation is not ported.
18. Written, in verification: every rule module of `docs/OSCRAFT_HANDOFF.md`, the draft and lobby modes, and the HUD. Left: talents have no texts in the source, items and abilities show as text because the packs have no icons, and only one sound file is packaged.

## Main thread

5. Done: the sea is one mesh of fixed slots and only changed tiles are written (cruise 32-36 to about 7-8 on both GPUs). What remains, about 6-7, is the per-selection pass over every selected leaf and the land heights.
6. Done: `prepare_cull` 24-35 to 8-11 ms/s in the flight and turn (17-19 for turn on AMD): one flat row per chunk settles most chunks, and the order sorts packed keys only when the eye moved enough.
7. `prepare_atlas` 10-11 in cruise (was 11-13): record centres are placed once per frame and tested per view from one flat list. About half of what is left is the cull itself.
8. `plan_leaves` 7-9 in cruise (0.5 in first view, 2 in the flight since the selection lag).
9. Done: the ball on the plain page keeps rolling, and its one ground contact is solved directly, bit for bit as Avian does. Its cost against the old 23-28 is still to be read from Kaggle.
10. `retire_patches` 5-6 in cruise, linear in live patches (about 1700 live). A tighter allowance for out-of-view shields was measured in two alternating rounds per GPU and changed neither the live count nor the time, so it was dropped.
11. Render schedule overhead (`run` 24-29, `get_component_and_ticks` 10): the number of systems that run each frame on a planet page.

## Garbage collection and size

12. Fixed: cruise majors had gone from 2 to 4 per minute with the overlap fix (patches built three times as fast, each job with its own promises and messages); jobs and results are packed now and the count is back. Still open: each major collection costs V8 work per compiled wasm function: 119,919 functions, 61.5 MB. Fat LTO gave 106,176 functions but no clear gain per collection.
13. Transfer size: the wasm is 44.8 MB (was 61.5) since the tree meshes and terrain textures became two fetched files (14.4 MB), and the renderer process uses about 120 MB less. CI checks the gzipped size of every shipped file against `scripts/wasm-size-budget.json`. The tree layers (0.4 MB) moved into the tree pack. Left in every worker: climate and sea bias (2 MB), which the workers read, and the sky tables (0.65 MB), which the first frame needs.

## Tests and tools

14. Done: the wall-clock streaming tests take turns, so `planet_lod` tests pass in parallel.
15. Kaggle T4 comparisons hold only within one run; pump-worker memory is unmeasured.
16. Done: `scripts/check-robustness.sh` covers canvas resize, a WebGPU adapter without timestamp queries, a lost device (the page reloads once) and whole-screen jumps. The per-commit check runs it.
