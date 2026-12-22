# Planet frame match (stage 1 poses)

Bevy planet (wasm-viewer, `?pose=<name>&still=1`) against spoint's tps-game at the bookmark that names the same pose (`?app=tps-game&bookmark=<name>`): orbit=out-100km, high=out-20km, low=out-5km, shoreline=coast. Both sides at 960x540. Regions by scripts/planet-regions.py: sky = top 30% (recorded, not gated), ground = the rest (gated at MAE 8.0, the moba terrain bar). The planet has no unit layer, so no units or other region applies.

| GPU | pose | sky MAE | ground MAE | gate 8.0 | overall MAE |
| --- | --- | --- | --- | --- | --- |
| nvidia | orbit | 129.865 | 101.428 | FAIL | 109.959 |
| nvidia | high | 74.217 | 83.749 | FAIL | 80.889 |
| nvidia | low | 79.687 | 82.007 | FAIL | 81.311 |
| nvidia | shoreline | 95.391 | 105.895 | FAIL | 102.744 |
| amd | orbit | 129.663 | 101.648 | FAIL | 110.053 |
| amd | high | 74.506 | 87.217 | FAIL | 83.404 |
| amd | low | 80.700 | 84.244 | FAIL | 83.181 |
| amd | shoreline | 95.257 | 105.418 | FAIL | 102.370 |

Every pose fails the ground gate on both GPUs. The bevy and spoint scenes are not the same view at these bookmarks: the bevy poses are built from CENSUS_ANCHOR (crates/planet/src/planet_poses.rs), and spoint's bookmarks are chart points from src/shared/bookmarks.js. No camera mapping between them is recorded yet, so the numbers measure a mismatch, not a renderer difference. The forest pose has no bevy handler yet.

## Bookmark-matched poses (NVIDIA RTX 3060)

high = out-20km, low = out-5km, shoreline = coast. The bevy camera is the measured spoint camera at each bookmark: absolute position, forward and up from spoint's frame, fov 70, near 0.3 (docs/PLANET_CAMERA.md). The spoint bookmarks are surface points at arc distance 5, 20 and 100 km from the anchor, not altitudes above it; the earlier high and low poses were 20 km and 5 km above the anchor, which was the mismatch.

| pose | ground MAE | sky MAE | ground MAE after per-channel brightness match | sky MAE after the same match |
| --- | --- | --- | --- | --- |
| high (out-20km) | 61.8 | 90.6 | 41.8 | 39.7 |
| low (out-5km) | 54.1 | 94.2 | 27.1 | 36.7 |
| shoreline (coast) | 57.3 | 114.4 | 35.4 | 77.0 |

Sky is darker in bevy (mean R 54 to 91 against 98 to 154 in spoint). After a brightness and contrast match the ground error is still 27 to 42, so the frames differ in content (terrain and shading), not only in colour. Orbit (100 km) has no spoint counterpart: spoint's local frame reaches about 87 degrees and its out-100km teleport fails. Forest is not ported.

## Bookmark-matched poses (AMD Radeon 680M)

Same cameras, same screenshot rules (overlays hidden), 960x540.

| pose | ground MAE | sky MAE |
| --- | --- | --- |
| high (out-20km) | 76.6 | 143.9 |
| low (out-5km) | 61.0 | 93.9 |
| shoreline (coast) | 60.0 | 115.0 |

Both GPUs fail the 8.0 ground gate by the same margin, so the gap is in the scene content, not the renderer's GPU.
