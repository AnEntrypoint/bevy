# Horizon GPU witnesses


## Horizon GPU witnesses (horizon-gpu3, bevy-vs-bevy CPU twin)

All six native GPU tests run and pass (tests live in the bin target, so the runner targets `--bin bevy-jayzee`):

- transmittance lookup: worst absolute difference 0.000489
- scattering lookup (multiple-scatter table): worst difference 0.19 of tolerance
- aerial perspective: worst 0.39 and 0.10 of tolerance
- display curve: worst absolute difference 0.00049
- sky radiance at ground, high, orbit: ground 269 pixels outside tolerance (0 by the sun); high and orbit 0

These compare bevy's GPU against bevy's own CPU twin. They are not spoint's values. The spoint-side probe_radiance and multiple-scatter comparisons are still open.
