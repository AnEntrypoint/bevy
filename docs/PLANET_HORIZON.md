# Horizon and lower-ground measurements (NVIDIA, high pose, spoint reference m13)

Ground MAE, sun gain and sky ACES, one change at a time, same pose, same reference:

| state | ground MAE | sky MAE | overall |
| --- | --- | --- | --- |
| main | 29.60 | 76.93 | 43.39 |
| sun marker (parity query fix) | 29.01 | 76.93 | 43.39 |
| legacy terrain light, sun gain 1.25 | 29.73 | 76.93 | 43.89 |
| legacy terrain light, sun gain 1.0 | 28.91 | 76.93 | 43.31 |
| legacy light 1.0 + SkyConfig.aces true | 27.86 | 78.82 | 43.15 |

The last row was reverted: the horizon got worse (red −109 at rows 30-60, against −56 before). Ground improved, so it is a trade, not a fix.

Mean sky colour per band (spoint, bevy at legacy 1.0, sky aces off):

- rows 30-60: spoint (233, 235, 225), bevy (124-165, 212-215, 223-224)
- rows 108-162: spoint (230, 233, 223), bevy (190, 218, 225)

spoint's horizon is near white. bevy's is cyan with low red. The top 54 rows of the spoint reference are page background and are excluded from the comparison.

## What the sky shader already matches

bevy's `atmosphere_sky.wgsl` sky_fragment is a line-for-line port of spoint's `sky-tsl.js`: SKY_TINT (0.82, 0.95, 1.22), SKY_EXPOSURE 48 to 14 by sun elevation, ACES, SKY_SATURATION 1.3. So the horizon red deficit is not in the sky tone curve or its constants. It comes from the radiance that feeds the curve, the scattering LUT, or from the sun direction it is sampled with.

## Open

- Compare bevy's `probe_radiance` against spoint's sky radiance at fixed elevations, before tone mapping, to find the channel where red drops.
- The bottom 54 rows of the terrain stay about +25 red and blue against spoint after the legacy port. Not explained by the sun gain (1.0 vs 1.25 moved them only slightly).
- ACES on the sky: the inverse and the post curve disagree in principle (`SkyConfig.aces` defaults false, `ToneMap::for_quality(High).aces` is 1.0), but turning it on made the horizon worse. Keep it off until the radiance matches.
