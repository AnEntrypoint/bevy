# Sun: pinned 0.3 against spoint's server start 0.5 (high pose, NVIDIA)

Same build, the viewer's `tod` parameter is the only change. Ground MAE, masked with scripts/planet-masks-spoint-high.json:

| sun | ground raw | ground masked | sprite region error |
| --- | --- | --- | --- |
| tod 0.3 (pinned, bevy START_FRACTION) | 28.860 | 26.234 | 42.818 |
| tod 0.5 (spoint server startFraction) | 32.404 | 29.637 | 50.376 |

Decision: keep the pinned sun at 0.3. The reference captures were taken with the clock pinned to 0.3 (scripts/gate-session-run.cjs, spointRun), so 0.3 is the matching sun, and 0.5 is worse on every measure. The `tod` parameter stays as a test hook; the default is unchanged.
