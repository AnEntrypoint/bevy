# Terrain lighting: spoint legacy model vs PBR, matched set

Ground MAE per pose, reference spoint m13. Lower is better.

| pose | GPU | PBR (main) | legacy, sky term on, gain 1.25 | legacy, sky term off, gain 1.25 | legacy final (sky off, gain 1.0) |
| --- | --- | --- | --- | --- | --- |
| high | NVIDIA | 29.10 | 27.56 | 28.06 | 28.54 |
| low | NVIDIA | 27.10 | 28.07 | 26.94 | 25.33 |
| shoreline | NVIDIA | 23.58 | 29.88 | 28.07 | 23.98 |
| high | AMD | 29.08 | | | 28.54 |
| low | AMD | 21.12 | | | 18.29 |
| shoreline | AMD | 23.47 | | | 23.86 |

Mean over the three poses: NVIDIA PBR 26.59, final 25.95. AMD PBR 24.56, final 23.56.

Per band (rows 216-540, six bands per pose), the final port against PBR:
- NVIDIA: 11 bands better, 7 worse. high 5 better, 1 worse; low 5 better, 1 worse; shoreline 1 better, 5 worse.
- AMD: 12 bands better, 6 worse.

## Decisions per term

- Sky balance term (SKY_BALANCE_TO_GREY, SKY_FILL_TINT, sky irradiance): removed. With it on, the high pose gains in bands 270-540 but low and shoreline lose in every band (about 12 band losses against 5 gains). Removal improves the mean on both GPUs.
- Sun gain 1.25 to 1.0: kept 1.0. Against the sky-off build at 1.25, gain 1.0 improves all 6 low bands and all 6 shoreline bands, and worsens 4 high bands.
- Direct sun (solar irradiance times transmittance to the sun, through atm_transmittance_to_sun_at_ground): kept. Ambient floor alone is far too dark (ground 45 to 50 at high and low).
- Ambient floor with spoint's night mix and terminator width 0.45: kept. Its separate contribution was not ablated.

## Open

- Shoreline is worse than PBR in most bands on both GPUs. The residual is a blue cast of +20 to +30 in the lower half of the frame. It comes from the direct term, since removing the direct term turns the frame far too dark, so it is not the ambient.
- The legacy port replaces the keyframe sun intensity in the terrain shader, so it does not use the sun light's illuminance any more. The parity fixture at light.rs:412 still checks the light itself and is unchanged.


## Horizon sky: what is ruled out

The horizon in spoint is near white (mean about 231, 234, 224 over rows 30-216). bevy's is cyan with low red (about 124-205 red, 212-221 green, 223-225 blue). Checked against spoint's sky:

- Constants match: Rayleigh (0.005802, 0.013558, 0.0331), Mie scatter 0.003996 with extinction 0.00444, radii 6360 and 6500 km, solar irradiance (1.474, 1.8504, 1.91198), tint (0.82, 0.95, 1.22), exposure 48 to 14 by sun elevation, saturation 1.3, the ACES display curve.
- The sun-elevation term is the same expression on both sides: dot(sun, normalize(camera)).
- The Mie phase matches. bevy's ATM_MIE_G2 is g squared (0.64), with 2g = 1.6, which is the g = 0.8 phase spoint uses.
- The camera altitude maps the same way on both sides (camera from centre times bottom over radius, against camWorldPos times s). s was not checked numerically.
- Turning on SkyConfig.aces to match the post tonemap made the horizon worse (red -109 at rows 30-60) and was reverted.

Not yet checked: the transmittance and multiple-scatter LUT bake against spoint's analytic sky, and the altitude scale s. Next probe: bevy's probe_radiance at a fixed elevation, against spoint's radiance at the same elevation.
