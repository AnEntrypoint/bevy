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

Every pose fails the ground gate on both GPUs. The bevy and spoint scenes are not the same view at these bookmarks: the bevy poses are built from CENSUS_ANCHOR (wasm-viewer/src/planet_poses.rs), and spoint's bookmarks are chart points from src/shared/bookmarks.js. No camera mapping between them is recorded yet, so the numbers measure a mismatch, not a renderer difference. The forest pose has no bevy handler yet.
