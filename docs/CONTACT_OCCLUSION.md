# Contact occlusion ablation (same run, both GPUs): reverted

Baseline (contact term off, same binary) against on, ground MAE from planet-regions.py. Lower is better.

| pose | GPU | off | on | change |
| --- | --- | --- | --- | --- |
| high | NVIDIA | 28.860 | 28.860 | 0.000 |
| low | NVIDIA | 25.328 | 25.307 | -0.021 |
| shoreline | NVIDIA | 23.964 | 23.957 | -0.007 |
| high | AMD | 28.860 | 28.860 | 0.000 |
| low | AMD | 18.349 | 18.368 | +0.019 |
| shoreline | AMD | 23.847 | 23.836 | -0.011 |

The term moves no band by more than 0.03 and the sign flips between GPUs, so it does not separate the shoreline from the reference. Reverted (7acad59). The stamp feed, field and shader term are in git history at c78b3b9 if the stamps need revisiting.

Note: the off baseline (28.860 high) is post sky-precision fix (b2b2e58), so it differs from the earlier pool-ablate base (28.537).
