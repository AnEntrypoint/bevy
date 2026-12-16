# Shading split at the high pose (anchor-up camera, NVIDIA)

Masked ground, reference scripts/planet-masks-spoint-high.json (HUD and sprite excluded), 321944 pixels. scripts/planet-shading-split.py:

- raw MAE 21.903
- mean RGB: bevy (193.7, 201.6, 196.1), spoint (214.0, 217.6, 209.7)
- colour offset bevy minus spoint: (-20.3, -16.0, -13.7)
- per-channel gain (bevy against spoint): (0.137, 0.438, 0.593)
- luminance correlation 0.805
- MAE after a per-channel gain and offset: 7.717, which is 35% of the raw error

Reading: about 65% of the ground error is a colour and tone mismatch (bevy is darker and warmer, with a compressed red range), and about 35% is structure. Terrain geometry is identical (docs/PLANET_GEOMETRY_AT_BOOKMARK.md) and the camera matches (docs/PLANET_CAMERA.md), so the colour part comes from the material path (albedo of the surface and how it is lit) and tone mapping. Next split: a debug pass that outputs albedo alone, and one with lighting alone, rendered in both.
