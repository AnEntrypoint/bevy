# S3 render parity table (lane 12.5, reference: oscraft WebGL2 frames)

Frames are 2560 by 1440 on both sides. Build: 17d6b43 (wasm-rts release, bindgen under the 1.5 GB limit). Scripts: scripts/rts-regions.py (regions), scripts/rts-capture-lane.sh (captures). Overall MAE is the mean absolute error over all RGB values, 0 to 255.

## Current numbers

| Tick | Overall | Sky (top 30%) | Terrain | Other | Units (projected boxes) |
|---|---|---|---|---|---|
| 64 | 6.06 | 0.06 | 6.74 | 8.60 | 22.6 on 2.1% |
| 1280 | 6.07 | 0.06 | 6.74 | 8.59 | 23.2 on 2.1% |

Units measured on real silhouettes (scripts for this step: pixels inside a projected box that are far from the sky and from the ground colour), tick 64: 42.9 on 0.24% of pixels, about 0.1 of the overall.

## Terrain floor (recorded)

The terrain term is at its floor for static textures. The evidence, from the reference ground at tick 64:

1. Camera: recovered from the reference's far ground corners. The fit residual is 0.1 px, and the target is (13.11, 12.01) on lane 12.5, (19.98, 0.83) on lane 4.5.
2. Dirt is not world-fixed. A colour map keyed by map position from lane 12.5, used to predict lane 4.5, does worse than a flat colour at every bin size from 0.125 to 2 map units (lane 4.5 MAE 10.83 to 9.33 against 9.15 flat). A decal or splat map would transfer between cameras.
3. Oscraft's grass and dirt textures do not carry the variation at its mapping. Best mean-matched texture: 10.5 to 12.9 against 8.17 flat. Fitted gain about -0.02 across scales and blur. A per-cell two-texture upper bound gets 7.43 with three parameters per cell, which overfits.
4. The residual is per-frame fine detail. Its standard deviation is about 9 at pixel scale and about 6.8 at a 31-pixel scale, and its correlation drops to 0.13 at 4 pixels and to zero by 16.

So a flat colour at the reference mean is the best static terrain: rest-class MAE 8.17 at tick 64, which is the floor for this class. The remaining terrain error is per-frame noise, not content.

## Units (open)

The largest unit term is interior colour: at tick 64, interior unit pixels are (81, 92, 64) in ours against (63, 74, 69) in the reference. Ours is warmer and greener. The scene's ambient light is set on the camera as a component, which the 0.20 renderer does not apply, so the ground is lit by the default global ambient (white, brightness 80) plus the directional light. The fix under test is a cooler GlobalAmbientLight.

## Stage status

Not at floor yet: units (colour), see above. Terrain is at its recorded floor.
