# Planet idle baseline (bookmark high pose, 960x540)

Settled pose high (out-20km), still=1, idle window = 10 s of requestAnimationFrame deltas after the pose settles (scripts/gate-session-run.cjs planet).

| GPU | idle frames | idle p50 | idle p99 | idle max | under-load p50 | under-load p99 | under-load max |
| --- | --- | --- | --- | --- | --- | --- | --- |
| NVIDIA RTX 3060 | 383 | 33.3 | 50.0 | 66.7 | 25.3 | 51.7 | 209.5 |
| AMD Radeon 680M | 342 | 33.3 | 66.7 | 83.3 | 37.8 | 83.2 | 246.8 |

Idle runs at about 30 fps on both GPUs (vsync-quantised frame deltas). The planet budget (docs/planet-parity.md dec:budget): while streaming, the frame time stays within 1 ms of the idle p99 and no frame exceeds twice it. Under load the frames exceed that on both GPUs (NVIDIA p99 51.7 against 50.0 + 1; AMD 83.2 against 66.7 + 1, max 246.8 against 2 x 66.7). The budget is not met here.
