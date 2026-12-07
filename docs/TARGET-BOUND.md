# Bounding target/

Queue item 7: target/ grew to 93 GB on 2026-12-03.

- 2026-12-07: target/ was 74 GB. target/wasm-viewer (9.0 GB, the old viewer build, built only by scripts/build-wasm.sh and scripts/rts-wasm-check.sh) was removed. target/ is now 65 GB.
- Kept: target/debug (witness binary), target/wasm-rts (game build), target/wasm-duel and the gltf and viewer caches, which the S3 and bridge windows read or rebuild from.
- Witness: /workspace/tmp/bevy/next/target-check.gate.out (cargo check --lib, CHECK_RC 0, 0 errors).

A rebuild of the viewer costs minutes and only happens when someone builds it. Anything that needs the viewer build should rebuild it into target/wasm-viewer.
