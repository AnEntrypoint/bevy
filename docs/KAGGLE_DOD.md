# Data-oriented redesign on Kaggle: before and after

Base is b9af9d6 (before the redesign). The candidates are dfcc16a (redesign HEAD) and 1a0a9ad (native patch-task cap back to 64). Every kernel builds both arms with `cargo build --release --locked` on the Kaggle machine and runs them interleaved in the same session (orders ABBA...), because Kaggle machines differ from one session to the next. The bench is `bevy-jayzee bench-planet` (src/bench_planet.rs), patched identically in every arm to emit raw per-frame arrays and a cold-start line. Scripts: `scripts/kaggle/`. Raw summaries: `docs/KAGGLE_DOD.json`.

- Clocks: `cpu` is the main thread's CPU time per frame (schedstat), and `main` is sim plus extract wall time. Both are in ms.
- Spikes: "over 2x idle" counts frames whose CPU time exceeds twice the idle p99 (the bench's own spike rule). The `>16.7` column counts frames over 16.7 ms of CPU.
- Cold settle: frames and wall time from app start at the 100 km pose until `planet_scene::settled` holds for 4 frames.
- Each cell is the median over the repeats.

## T4 GPU (NVIDIA 580.178.04 Vulkan), stock bench lengths, 3 repeats per arm

Xeon 2.0 GHz, 4 vCPUs. Vulkan needed the driver's full user-space install (see AGENTS.md).

| arm | path | cpu p50 | p95 | p99 | max | main p50 | main p99 | render p50 | over 2x idle | >16.7 |
|---|---|---|---|---|---|---|---|---|---|---|
| base b9af9d6 | flight | 4.59 | 5.44 | 6.00 | 7.93 | 3.35 | 4.85 | 6.56 | 0 | 0 |
| new 1a0a9ad | flight | 4.64 | 5.51 | 6.26 | 7.39 | 3.51 | 4.97 | 6.84 | 0 | 0 |
| base b9af9d6 | ground | 4.96 | 5.81 | 6.29 | 7.91 | 3.89 | 5.53 | 6.59 | 0 | 0 |
| new 1a0a9ad | ground | 4.88 | 5.86 | 6.45 | 7.99 | 3.79 | 5.29 | 6.92 | 0 | 0 |

| arm | cold settle frames (each run) | cold settle wall s (median) | main-thread CPU in cold settle |
|---|---|---|---|
| base | 818, 1321, 1294 | 9.2 | 3.6 s |
| new | 995, 1496, 1451 | 11.3 | 4.4 s |

## lavapipe (CPU Vulkan), short fixed lengths, 3 to 4 repeats per arm

Xeon 2.0 to 2.2 GHz, 4 vCPUs. Each frame takes about 200 to 260 ms in the render world, so these runs measure main-thread CPU, not frame rate.

| run | arm | path | cpu p50 | p95 | p99 | max | over 2x idle | >16.7 | spawn frames |
|---|---|---|---|---|---|---|---|---|---|
| v3 | base | flight | 5.80 | 6.99 | 7.48 | 9.05 | 0 | 0 | 304 |
| v3 | dfcc16a | flight | 5.98 | 6.82 | 7.26 | 9.47 | 0 | 0 | 561 |
| v3 | base | ground | 6.26 | 7.12 | 7.72 | 9.45 | 0 | 0 | 401 |
| v3 | dfcc16a | ground | 6.14 | 6.96 | 7.52 | 9.12 | 0 | 0 | 401 |
| v4 | base | flight | 6.53 | 7.61 | 9.02 | 11.60 | 0 | 0 | 305 |
| v4 | 1a0a9ad | flight | 6.43 | 7.80 | 9.37 | 9.90 | 0 | 0 | 304 |
| v4 | base | ground | 6.95 | 7.76 | 8.69 | 14.80 | 0 | 0 | 401 |
| v4 | 1a0a9ad | ground | 6.84 | 7.65 | 8.83 | 13.95 | 0 | 0 | 401 |

Cold settle, in frames (identical in every repeat) and wall time: base 111 frames (13.9 s in v3, 18.6 s in v4); dfcc16a 633 frames (47.8 s); 1a0a9ad 625 frames (59.8 s).

## Which stage moved cold settle (lavapipe, 3 repeats per arm, every arm built from one checkout path)

| arm | commit | cold settle frames | wall s (median) | last frame unsettled: veg-tasks / trees-baked / patch-tasks |
|---|---|---|---|---|
| base | b9af9d6 | 110 | 18.8 | 105 / 2 / 43 |
| S3 pump | 3c85a18 | 110 | 18.4 | 105 / 2 / 43 |
| S1 height | 310fadf | 110 | 18.9 | 105 / 2 / 43 |
| S1 terrain | 707613e | 110 | 19.1 | 105 / 2 / 82 |
| S3 LUTs | 35e706f | 110 | 18.4 | 105 / 2 / 82 |
| S3 sky | d3132ea | 110 | 18.5 | 106 / 2 / 81 |
| S3 water | 002a358 | 110 | 19.5 | 105 / 2 / 82 |
| S2 vegetation | 032ead8 | 621 | 61.9 | 612 / 34 / 82 |
| 1a0a9ad | 1a0a9ad | 621 | 61.0 | 614 / 34 / 44 |

## What it shows per stage

- **S1 terrain (707613e, 310fadf).** Per-frame main-thread CPU is unchanged within noise on both devices. The native cap of 8 patch tasks in 707613e spread terrain spawns over more frames (561 against 304 spawn frames in flight on lavapipe) and held `patch-tasks` until frame 82 instead of 43. It never set the cold settle, which vegetation holds until frame 105. 1a0a9ad restores 64 natively, and spawn frames return to 304.
- **S2 vegetation (032ead8).** This is the whole cold-settle regression. Vegetation tasks, queued chunks and uploads stay unsettled until frame 612 instead of 105, and `trees-baked` until frame 34 instead of 2. Cold settle goes from 110 to 621 frames on lavapipe (18.8 to 61.9 s) and, on the T4, from a median of 1294 to 1451 frames (9.2 to 11.3 s). The per-frame streaming budget (16 spawns and 16 finishes per frame, a 1.5 ms slice) and the staged tree uploads and atlas bake (one layer or species per frame) are the mechanisms named in that commit. Steady-state frames are unchanged. No run had a frame over 16.7 ms CPU in either path.
- **S3 per-frame (3c85a18, 002a358, 35e706f, plus d3132ea).** No measurable change in native main-thread CPU, and cold settle stays at 110 frames. The S3 work targets the wasm frame pump, uniform churn and the LUT bake. Natively the `luts` reason cleared by frame 3 before 35e706f and is absent after it, and the pump is a wasm path, so these stages cannot show here.

## Caveats

- These are native Linux timings. The redesign targets the wasm build in a browser, where the main thread does all streaming and S3's pump and S2's budgets apply directly, so native results bound only the CPU-side work.
- lavapipe rasterises on the same 4 vCPUs the bench measures. Its figures are main-thread CPU only, and its frame rate is not meaningful.
- On the T4, cold-settle frame counts vary from run to run (818 to 1321 for the same binary) because they depend on how fast the patch and vegetation tasks finish on the CPU relative to fast frames. On lavapipe they are identical in every repeat.
- Kaggle machines vary between sessions (2.0 GHz vs 2.2 GHz Xeon here), so compare only within one table, where the arms ran interleaved.
- The lavapipe tables use shortened lengths: 200-frame legs, 1200 ground frames and a 900-frame settle limit. The T4 table uses the stock lengths.

## Terrain GPU tests

Five `planet_material::terrain` tests fail at a33b241 with the same figures on the T4 and on lavapipe: orbit image with 24 distinct colours, aerial perspective changing 0 px, GPU census `[0, 2304, 0, 0]` against the CPU's `[323, 193, 1321, 467]`. A single-checkout Kaggle run found the same five failing at b9af9d6, 73134da and a33b241, so they are pre-existing and not caused by the redesign. They were later root-caused in cb5ccf9 and 07afbd9 (a missing Sun marker, and NO_LAYER in the test mesh).

## Vegetation settle (native bench, T4 GPU)

Cold settle at the 100 km pose, from app start until the planet settles.

| build | settle frames | settle wall s |
|---|---|---|
| base | 110 | 16.6 |
| pre (before the fix) | 617 | 50.7 |
| fix 84f6dac | 109 | 16.1 |
