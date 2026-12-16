# Planet match: masked score and ranked render causes

## Regression closed (stillness budget)

High, NVIDIA, same capture script:
- budget off (scale 1): settle 239 s, ground 28.860, sky 76.926.
- budget on, before publication gating (690496b): settle 79 s, ground 53.148 (regression).
- budget on, with publication gating (0505ea1, includes 54d3592): settle 70 s, held 79 s, stats 81 s, ground 28.860, sky 76.926. Capture wall time 535 s, most of it the artifact download on a cold cache; the pose itself took about 81 s.

The regression is closed. The budget speeds settle, and the chunk table publishes a chunk only after its instance bytes have drained.

## Reference HUD and sprite, masked

The spoint high reference contains game HUD and a character sprite. `scripts/planet-masked-score.py` masks the HUD (top bar, minimap, ammo, health bar, debug badge) and the sprite (character and "Click to play" overlay) with the rectangles in `scripts/planet-masks-spoint-high.json`. The overlay was checked by eye.

| score | ground MAE |
| --- | --- |
| raw (unmasked) | 28.860 |
| masked | 26.234 |
| HUD region alone | 59.764 |
| sprite region alone | 42.818 |

The HUD and sprite cost about 2.6 points of the ground score. About 26 points are real render difference.

## Ranked render causes (high pose, NVIDIA)

The cameras are the same: the bevy poses are the measured spoint cameras at each bookmark (docs/PLANET_CAMERA.md). The pictures still differ: the reference shows a white-sky snow slope rising to the right, bevy shows pale dunes under a blue sky with a sea at the left horizon.

Inputs checked and matching: seed 1337, radius 63600, anchor direction, relief scale 0.001 (bevy's default is radius / 63.6e6), hash version 2 (bevy `Integer`, per docs/planet-parity.md), camera position and orientation.

1. Terrain surface and material at the 20 km bookmark (top). The generator inputs match, so the difference is in something they don't cover: the climate and biome path that colours the surface (snow against sand), or the material shading. Not proven; next step is to compare spoint's climate at the bookmark with bevy's climate bake.
2. Sky and sun (second). The reference sky is white and bevy's is blue. Spoint's tps-game uses a time-of-day with startFraction 0.5 and a server-authoritative clock; the bevy capture pins its sun. Sky brightness and shading both depend on sun elevation, so a sun mismatch would move the sky and the ground together.
3. Shading after the brightness match (third). Earlier measurement: ground error stays 27 to 42 after a brightness and contrast match, so colour alone does not explain the gap.
4. HUD and sprite (fourth, and now masked): about 2.6 points.

The baked heightfield (`apps/world/tps-game.hf`, 256 m around the spawn) does not cover the 20 km bookmark, so it is not the source of the high pose's terrain.
