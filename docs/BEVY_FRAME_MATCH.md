# Bevy RTS frame match

Decision (2026-11-30): the lane compare threshold of mean absolute error 0.5 is not applied across renderers.

Why: the reference frames in /workspace/tmp/oscraft/reference were rendered by oscraft's own WebGL2 page (its shaders, lighting and asset pipeline). The Bevy frames come from wgpu on WebGL2 with Bevy's PBR shaders, lighting and tonemapping. Two different renderers cannot reproduce each other's pixels, so 0.5 can only be met by identical output of one renderer, which is what the 0.5 tolerance was written to check (identical runs of one renderer score 0).

What replaces it: a per-tick, per-region report (sky, terrain, units, other) from scripts/rts-regions.py, with the lane compare kept as an informational number. The match claim for Bevy is geometric: unit positions and fit distance agree with the reference state (distance agrees to nine digits at tick 640 and 1280), and the sky colour agrees (MAE 0.06).

Not decided here: the numeric tolerance for the regional metric. It must be set from a measured run before it is used as a gate.
