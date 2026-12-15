# Ambient ADD term ablation (AMBIENT_FLOOR_ADD_LEGACY zeroed)

Build with the ADD term set to zero, captured with the matched planet set (scripts/terrain-ablate-add.sh, gate ticket terrain-ablate-add), against the m13 spoint references. Ground MAE (lower is better):

| pose | GPU | ADD zeroed | with ADD (earlier, same port) |
| --- | --- | --- | --- |
| high | NVIDIA | 30.90 | 28.54 |
| low | NVIDIA | 29.40 | 25.33 |
| shoreline | NVIDIA | 19.51 | 23.98 |
| high | AMD | 30.91 | 28.54 |
| shoreline | AMD | 19.45 | 23.86 |
| low | AMD | missing (capture failed) | 18.29 |

The "with ADD" column is from earlier runs of the same legacy port (sky term removed, gain 1.0), not from the same run, so the comparison is indicative only.

Reading: zeroing the ADD term worsens high and low (about +2.4 and +4.1 on NVIDIA) and improves shoreline (about -4.5). The term is kept as is; the shoreline gain is the open question. A same-run baseline and the AMD low capture are still needed before any change to the shader.
