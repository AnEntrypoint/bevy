# Wet-pool weighting in legacy_lit (spoint port)

Same-run comparison, base (origin/main shader) against pool (ci/wet-pool-legacy), from the pool-ablate ticket. Both GPUs capture the same planet set. Ground MAE from scripts/planet-regions.py against the spoint-m13 references (lower is better):

| pose | GPU | base | pool | change |
| --- | --- | --- | --- | --- |
| high | NVIDIA | 28.537 | 28.536 | -0.001 |
| low | NVIDIA | 25.345 | 25.282 | -0.063 |
| shoreline | NVIDIA | 23.977 | 23.956 | -0.021 |
| high | AMD | 28.535 | 28.535 | 0.000 |
| low | AMD | 18.350 | 18.325 | -0.025 |
| shoreline | AMD | 23.857 | 23.853 | -0.004 |

Every change is under 0.07 and the shoreline bands move by at most 0.02. The pool term is not what separates the shoreline band from the reference.

Decision: revert. The branch ci/wet-pool-legacy is kept unmerged as the record. Contact occlusion was not ported in that branch.

Contact occlusion (open): spoint's field is filled by ContactOcclusionField from rock, tree, vegetation and grass contact stamps (client/core/Rocks.js, Vegetation.js, PlacementScheduler.js). Bevy has the same kinds of placed objects in crates/planet/src/planet_veg, but no chunked occlusion field, so porting it needs a field build, chunk load and recentre, and a GPU upload. It is a feature-sized port, not a term to add to legacy_lit.

Horizon (open): the multiple-scatter LUT bake and probe_radiance (crates/planet/src/planet_sky/sky.rs, ProbeRadiance) still need a witness and a GPU run.
