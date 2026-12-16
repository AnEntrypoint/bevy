# Climate at the 20 km bookmark: spoint and bevy agree

Point: the out-20km bookmark's position, normalised (planet-centred), seed 1337, climate sampled at detail level 7 on both sides.

| | face | fu | fv | temp | humidity | sea bias | elevation amplitude |
| --- | --- | --- | --- | --- | --- | --- | --- |
| spoint (`scripts/spoint-climate-cpu.mjs`, createAnchorField.sampleUV) | 4 | 0.291016331819 | 0.635735723423 | 0.9004817605 | 0.4402297437 | 1125.912109375 | 17.798013687 |
| bevy (`bookmark_probe::the_bookmark_climate_dump`, sample_uv level 7) | 4 | 0.291016331819 | 0.635735723423 | 0.9004817605 | 0.4402297437 | 1125.912109375 | 17.798013687 |

Identical to the printed precision. The biome colour inputs (temperature, humidity) agree, so climate does not explain the snow against dune difference.

## Ranked render causes, after this

1. Terrain geometry at the bookmark: the surface shape differs (the reference slope rises to the right, bevy's horizon sits higher). Climate matches, so the difference is in height or in the baked mesh spoint renders from. Not yet compared.
2. Renderer material path: the same climate can still give different albedo through the surface splat and the terrain shading in bevy against spoint's tsl path. Not yet compared.
3. Sun and sky: a time-of-day test is queued (`scripts/sun-compare.sh`, start fraction 0.3 against spoint's server start 0.5).
4. HUD and sprite: masked (2.6 points).
