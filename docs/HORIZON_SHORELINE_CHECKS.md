# Horizon and shoreline checks (read-only, before the GPU batch)

## Horizon sky: constants and coordinate checks

- LUT ground radius: bevy's `atm_transmittance_to_sun_at_ground` uses `ATM_BOTTOM + 0.5`; spoint's `groundR` in `sky-tsl.js` is `ATM_BOTTOM + 0.5`. Same. Ruled out.
- Camera altitude scale: bevy's `cam_atm = from_centre * (ATM_BOTTOM / radius)`; spoint's `camAtm.set(camWorldPos * ATM_BOTTOM / radius)`, and spoint's `camWorldPos` is already relative to the planet centre (`planet-orchestrator.js` takes `camDist = hypot(camWorldPos)`). Same scale and origin. Ruled out.
- Still open: the multiple-scatter LUT bake (bevy bakes its own; spoint's `marchRadiance` bakes its own) and `probe_radiance` against spoint's radiance at a fixed elevation. Both need a GPU run.

## Shoreline blue cast

Per-band data (legacy port, sky term removed, gain 1.0; NVIDIA and AMD, see docs/PLANET_LIGHTING_BANDS.md): the cast is +20 to +30 in the lower half of the shoreline pose and not in high or low. The ADD ablation (docs/TERRAIN_ADD_ABLATION.md) improves shoreline by about 4.5 when the ADD term is zeroed, so the ADD floor contributes to the cast. The remaining cast is not explained by ADD alone; the next check is the direct term's transmittance at the shoreline sun angle.
