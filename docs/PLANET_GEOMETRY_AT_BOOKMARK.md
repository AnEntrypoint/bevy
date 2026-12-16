# Terrain geometry at the out-20km bookmark: identical

Heights from spoint's CPU sampler (`scripts/spoint-height-cpu.mjs`, createHeightSampler seed 1337, radius 63600, reliefScale 0.001, hashVersion 2) and bevy's `Planet::height` on the default globe (`globe::geometry_probe`, env BEVY_GEO_DIRS), at the same directions:

- Nine points on a 4 km square around the ground point (±2 km east and north): spoint and bevy agree to 0.0001 m at every point (heights 213 to 218 m).
- Eighteen points along the camera's forward heading, 5 to 120 km out, at -20, 0 and +20 degrees lateral: agree to 0.001 m at every point (heights -25 to 218 m).

The planet is the same planet, out to the horizon, in the direction the camera looks. The slope-against-horizon difference in the high pose is therefore not a terrain-generation difference. Remaining candidates, in order:
1. Camera orientation: the forward and up vectors, or the roll, as rendered on each side. The bevy poses are the measured spoint cameras (docs/PLANET_CAMERA.md), so check what was measured and at which state.
2. The render path's mesh and LOD for terrain beyond the near rings, which sets the silhouette.
3. Framing: crop or aspect of the reference relative to the bevy capture.
