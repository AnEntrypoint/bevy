# Horizon and shoreline checks (read-only, before the GPU batch)

## Horizon sky: constants and coordinate checks

- LUT ground radius: bevy's `atm_transmittance_to_sun_at_ground` uses `ATM_BOTTOM + 0.5`; spoint's `groundR` in `sky-tsl.js` is `ATM_BOTTOM + 0.5`. Same. Ruled out.
- Camera altitude scale: bevy's `cam_atm = from_centre * (ATM_BOTTOM / radius)`; spoint's `camAtm.set(camWorldPos * ATM_BOTTOM / radius)`, and spoint's `camWorldPos` is already relative to the planet centre (`planet-orchestrator.js` takes `camDist = hypot(camWorldPos)`). Same scale and origin. Ruled out.
- Still open: the multiple-scatter LUT bake (bevy bakes its own; spoint's `marchRadiance` bakes its own) and `probe_radiance` against spoint's radiance at a fixed elevation. Both need a GPU run.

## Shoreline blue cast

Per-band data (legacy port, sky term removed, gain 1.0; NVIDIA and AMD, see docs/PLANET_LIGHTING_BANDS.md): the cast is +20 to +30 in the lower half of the shoreline pose and not in high or low. The ADD ablation (docs/TERRAIN_ADD_ABLATION.md) improves shoreline by about 4.5 when the ADD term is zeroed, so the ADD floor contributes to the cast. The remaining cast is not explained by ADD alone; the next check is the direct term's transmittance at the shoreline sun angle.


## Shoreline cast: where it is not (same-run check)

- The sun elevation is the same in every pose: the capture pins the clock with `setFraction(0.3)` on both sides (`scripts/gate-session-run.cjs`). So the shoreline cast is not a sun-angle effect; the transmittance at a shoreline sun angle is not the cause.
- The ADD floor contributes (zeroing it improves shoreline by about 4.4 on both GPUs) but the cast remains (see TERRAIN_ADD_ABLATION.md).

## Shoreline cast: what it probably is

The shoreline pose looks down at the coast, so the lower half of the frame is water or sand, where spoint's lighting applies a wet-pool term (`poolWeight`, `poolKeep`, `specExp` in `terrain-lighting-tsl.js`) and a contact-occlusion factor (`contactOcc`). The legacy port in bevy does not include either: `legacy_lit` has no wet-pool or contact term. The next experiment is to port the wet-pool and contact-occlusion terms from spoint and measure the shoreline bands on both GPUs, with the same-run baseline. Not done in this change; it needs the pool and occlusion inputs (`wetPool.pool`, the contact-occlusion factor) wired into the terrain material.
