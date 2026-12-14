# Planet frame time, both host GPUs

Bevy planet wasm (release, wasm-viewer), 960x540, through the playwriter gate sessions. Stats from the probe's recorder (scripts/gate/planet-frame.js with wasm-frame-probe.cjs). Times in ms per frame from the app-ready mark to the done mark (flightDone for the flight path, poseSettled for a pose).

| GPU | run | frames | p50 | p99 | max | last-300 p99 |
| --- | --- | --- | --- | --- | --- | --- |
| nvidia | flight | 1799 | 26.39 | 42.03 | 147.65 | 45.74 |
| nvidia | orbit | 1442 | 24.72 | 35.21 | 122.27 | 35.11 |
| nvidia | high | 1476 | 27.19 | 40.02 | 122.8 | 33.47 |
| nvidia | low | 1470 | 26.21 | 48.25 | 120.69 | 31.7 |
| nvidia | shoreline | 1071 | 26.39 | 39.76 | 128.55 | 39.76 |
| amd | flight | 1799 | 17 | 38.81 | 134.58 | 28.07 |
| amd | orbit | 1683 | 16.66 | 33.12 | 123.54 | 26.89 |
| amd | high | 1987 | 16.83 | 35.35 | 135.91 | 19.63 |
| amd | low | 2188 | 16.98 | 39.58 | 137.57 | 54.14 |
| amd | shoreline | 6548 | 18.54 | 33.55 | 613.41 | 34.96 |

No idle baseline is recorded: the pose runs have no idle phase, so the idle p99 used by the planet budget (1 ms over idle p99, no frame over twice it) is not measured. The overTwiceIdleP99 field the probe prints is 0 for that reason and is not a result. The AMD shoreline run has one 613 ms frame (max); the other max values sit at 120 to 148 ms. The flight p50 differs between runs (NVIDIA flight 16.9 ms in the earlier single-run measurement, 26.4 ms here), so the run-to-run spread is wider than these single runs show.
