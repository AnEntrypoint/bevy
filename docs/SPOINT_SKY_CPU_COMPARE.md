# Spoint sky and scattering LUT vs bevy (CPU, no GPU)

Method: `scripts/spoint-probe-cpu.mjs` imports spoint's own transmittance and scattering LUT bakes (`/workspace/spoint/packages/mapspinner/src`, spoint 5f43c86c) and runs a headless port of spoint's sky formula (`marchSteps`, horizon blend, halo, sun disc from `tsl/sky-tsl.js`). Bevy side: `the_cpu_reference_dump_for_the_spoint_comparison` (env `BEVY_REF_DUMP`) dumps bevy's transmittance and scattering lookups and the bevy probe radiance for the ground, high and orbit poses. Same rays, same sun, same camera position.

Results (relative difference, bevy as reference):

- Transmittance LUT, 504 samples: max 3.58e-10, p99 3.47e-10.
- Scattering (multiple-scatter) LUT, 6048 samples: max 4.29e-4, p99 3.65e-4.
- Probe radiance ground, 57600 px x 3 channels: max 3.43e-4, p99 2.41e-4, 0 px outside bevy's 1% tolerance.
- Probe radiance high, 57600 px x 3 channels: max 3.26e-4, p99 1.78e-4, 0 px outside bevy's 1% tolerance.
- Probe radiance orbit, 57600 px x 3 channels: max 2.13e-4, p99 1.18e-4, 0 px outside bevy's 1% tolerance.

Reading: bevy's sky and LUTs agree with spoint's formulas to better than 0.05% at every sampled point, far inside bevy's own 1% test tolerance. This closes the spoint-side items for the horizon checks.

Limits: spoint's GPU was not run; the spoint side is the JS port of its TSL formula, run on CPU. The GPU side of bevy is checked separately against bevy's CPU twin (horizon-gpu3, all pass).
