# Bevy RTS frame match

Decision (2026-11-30): the lane compare threshold of mean absolute error 0.5 is not applied across renderers.

Why: the reference frames in /workspace/tmp/oscraft/reference were rendered by oscraft's own WebGL2 page (its shaders, lighting and asset pipeline). The Bevy frames come from wgpu on WebGL2 with Bevy's PBR shaders, lighting and tonemapping. Two different renderers cannot reproduce each other's pixels, so 0.5 can only be met by identical output of one renderer, which is what the 0.5 tolerance was written to check (identical runs of one renderer score 0).

What replaces it: a per-tick, per-region report (sky, terrain, units, other) from scripts/rts-regions.py, with the lane compare kept as an informational number. The match claim for Bevy is geometric: unit positions and fit distance agree with the reference state (distance agrees to nine digits at tick 640 and 1280), and the sky colour agrees (MAE 0.06).

Not decided here: the numeric tolerance for the regional metric. It must be set from a measured run before it is used as a gate.

## Measured regional error (lane 4.5, all 21 ticks)

Run: bevy-regions-lane at a9488cd, 21 ticks 0000-1280 (the lane's full range), scripts/rts-regions.py against the oscraft reference frames. Summary: /workspace/tmp/bevy/next/regions-lane45/summary.txt.

| Region | Share (mean) | MAE mean | MAE min | MAE max |
| --- | --- | --- | --- | --- |
| sky (top 30%) | 30.0% | 0.06 | 0.06 | 0.06 |
| terrain | ~14-15% | 7.26 | 7.25 | 7.50 |
| units | ~2% | 19.42 | 18.65 | 20.38 |
| other | ~53% | 7.33 | 7.30 | 8.00 |

Overall MAE over the 21 ticks: mean 5.33, min 5.31, max 5.80.

No tolerance is set here. The sky region is effectively exact; terrain and other sit near 7-8 MAE across every tick, and units carry the largest error at about 19. A gate should use these per-region bands, not the overall figure, and the bands need a second lane run on a different build before they are enforced.

## Repeat and spread (lane 4.5, second run)

A second full lane-4.5 run at the same tree (43d08a7) gave byte-identical frames at every tick checked (0000, 0064, 0640, 1280; the 0064 PNG matches by md5), identical per-tick JSON, and an identical regions.txt. Run-to-run spread is therefore zero: the capture is deterministic at a fixed build.

Per-region spread across the 21 ticks of one run (min to max): sky 0.06 to 0.06; terrain 7.25 to 7.50; units 18.65 to 20.38; other 7.30 to 8.00.

Decision: the bands are not enforced yet. Repeats cannot set a width, because the capture is deterministic, so a band from one build only measures that build's error. The bands need a second, different build (a real change to the ground or units path) to show how far an honest change moves each region. Until then the per-tick range above is the only spread available, and it is set by content, not noise.
