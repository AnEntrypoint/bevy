# Drawing the planet environment in the game

The game's WebGPU build (`gpu` feature of `wasm-game`) draws the planet of `crates/planet` (terrain, sea, shore water, sky, clouds, rain, vegetation) around its flat map. The WebGL2 build (`gl`) keeps the present environment: the terrain atlas and the vegetation cull need storage buffers and compute, which WebGL2 lacks. The code was written on 2026-12-22 and had not been compiled or drawn when this was noted; the section "Written differently" lists where it departs from the steps.

## Limits that hold throughout

- The planet is drawn only. The match state stays in `crates/engine`, and living state in `jayzee-world`; no height, pick or visibility answer from the planet enters an order or a hash. A WebGPU host and a WebGL2 joiner must keep equal hashes, which `scripts/game-wire.sh` checks in both roles.
- One clock. Water, wind and time of day read the shared clock of `jayzee-world`, not `Time`, so two players see the same wave.
- The planet's cost is counted against the game's frame and download, on a network of about 1 Mbit/s.

## Written differently

- The pad and the vegetation mask are the map's own rectangle (`crates/planet/src/height/plot.rs`), not a disc: a disc around a square map flattens and clears the ground beside its edges.
- The game does not use the viewer's `WinitUpdateGate` and `WinitStartupWarmup`: they would delay the lobby. The planet's pipelines and streaming stay on hold (`StreamHold`) until the page calls `release_planet()` once a match is playable.
- The tone map does not write the swapchain itself in the game (`WRITE_OUTPUT_DIRECTLY` is false), because the UI draws on the main texture after it.
- Only the terrain pack ships with the game, gzipped (`planet-terrain.gz.bin`); `web/planet-host.mjs` fetches it in ranges, pausing while peers need the line. The map's place grows no trees, inland rocks or grass (`GlobeWorld::grows_inland` is false), so the tree pack named below is not shipped.
- Weather and time of day come from `crates/planet/src/map_sky.rs`, a function of the match seed and tick; it is drawn only.
- The game's page is a scenario of `scripts/check-terrain-holes.sh` when `TERRAIN_GAME_DIR` names the built `web` directory.

## A site without the planet

`web/game/site.mjs` holds one setting, `export const site = { planet: true };`. A site that writes `false` there (anything but a plain `true` counts as false) gets the third build, `bevy-game-bare`, which is the WebGPU game compiled without this environment (`gpu` feature without `planet`). No address can bring the planet back, because its code is not in that build. The bundle's `manifest.json` names the file, both texts and the files only the planet needs (`planetSwitch`, `planetFiles`), so a deploy can write the switch and leave those files out. The address `?planet=0` still turns the planet off for one page of the full build.

`scripts/check-planet-off.cjs` (part of `scripts/game-wire.sh`) plays a match both ways and records every request.

## What blocked it before the move

| Fact | Consequence |
| --- | --- |
| The planet modules belong to the `bevy-jayzee` binary (`src/main.rs`). `wasm-viewer/src` reaches them through symlinks, and they name each other by `crate::` paths. | `wasm-game` cannot import them from the library. |
| `globe::equip_camera` gives every new `Camera3d` HDR, exposure, the planet's tone map and `Tonemapping::None`. | The game's materials, lit by 3500 lux with no HDR, change brightness. |
| `globe::frame_globe_camera` moves every `Camera3d`. | It fights the game's camera, so it must not be registered. |
| `globe::register` starts Avian bodies, gravity and ground colliders at 60 Hz. | The game needs none of it: its simulation is the 16 Hz lockstep engine. |
| `web/pump-worker.js` imports `bevy-jayzee-wasm.js` by name, and `startPumpWorkers` lives in `web/wasm-boot.js`. | The game page has no workers, and a patch built on the main thread costs frames. |
| Tree and terrain packs come from `window.__planetAsset` in `web/wasm-boot.js`, with the key list from `wasm-viewer/build.rs`. | The game page must supply both. |

## Steps

### 1. Share the modules

Move the drawing modules into `crates/planet` (library `jayzee-planet`): `cave_sdf`, `frame_clock`, `globe`, `height`, `js_math`, `planet_assets`, `planet_lod`, `planet_material`, `planet_scene`, `planet_sky`, `planet_veg`, `planet_water`, `refusal`, `rock_shapes`, `rock_tri_table`, `vec3`, `pipeline_budget` and `startup_warmup`. Inside the crate the `crate::` paths stay valid.

- `src/main.rs` and `wasm-viewer/src/lib.rs`: `use jayzee_planet::{...}` in place of `mod`; delete the symlinks in `wasm-viewer/src`.
- `crates/planet/src/globe.rs`: split it. The world (`GlobeWorld`, `surface_position`, `orientation`, `quadtree_config`, `equip_camera`) moves; the Avian half (`register`, bodies, gravity, colliders, with `physics_gate` and `ground_step`) stays behind a `physics` feature the game leaves off. `GlobeFocus` moves, because the lights read it.
- `wasm-viewer/build.rs`: its asset key list moves to `crates/planet/build.rs`.
- `scripts/wasm-inputs.txt`, `.github/workflows/ci.yml` (`planet-tests`): follow the paths.

This touches files of nearly every writer, so it belongs in a pass of its own once their work is in. Symlinks and `mod` lines in `wasm-game/src/lib.rs` under `#[cfg(feature = "gpu")]` would work without the move, as the viewer does it, at the price of a third copy of the module list and of compiling about 16,800 lines inside the game crate.

### 2. Dependencies

`wasm-game/Cargo.toml`: `jayzee-planet` as an optional dependency, `gpu = ["bevy/webgpu", "dep:jayzee-planet"]`, plus `wasm-bindgen-futures` and the `web-sys` features of the pump (`MessageChannel`, `MessagePort`, `Performance`, `UrlSearchParams`). `bevy_pbr` and `wgpu` are already patched to the vendored crates. Add the `bevy_winit` patch for `WinitUpdateGate` and `WinitStartupWarmup`.

### 3. A place for the map

New file `wasm-game/src/environment.rs`, `#[cfg(feature = "gpu")]`, with `EnvironmentPlugin`:

- Anchor: a fixed direction on the default globe (radius 63,600 m), on land near a coast. The map frame is the tangent frame there, with map y along the local up.
- Pad: one `CarveConfig::Centre { x, z, radius_m, falloff_m }` in `PlanetConfig.carves` flattens the ground under the map and eases into the relief. The planet sags about 3 cm over a 64 m half map, so the pad is set 5 to 10 cm below the game's ground plane. A carve changes heights, so the shipped tables of climate and sea bias must be checked against the carved planet before they are reused.
- Origin: the planet uses `FloatingOrigin` and rebases, while the game's units use plain scene coordinates of one unit per cell. Pin the origin at the anchor for the match and never add `rebase_system`: the camera stays within some hundred metres of it. The patch, water and vegetation shaders draw in world axes and cannot be turned, so the game's scene turns instead: it is parented to one `MapRoot` entity carrying the map frame, and the camera's pose is multiplied by the same frame.
- Order: the camera moves before `LeafSelection`, as `drive_pose` does in the viewer.

`wasm-game/src/scene.rs` then changes in five places: spawns become children of `MapRoot`; the camera transform passes through the map frame; the pick ray passes through its inverse; the skirt and its ground plane are left out when the environment is present; the sun and ambient light come from `planet_sky::light`.

### 4. Plugins

From `environment.rs`, in the viewer's order (`wasm-viewer/src/lib.rs`): `AtlasEnabled(true)` and `InstanceTable`, `PipelineBudgetPlugin` with `planet_shader_keys.txt`, the `PumpFrame` schedule before `First`, then `planet_scene::add_planet(app, &globe)`. Leave out `globe::register`, `frame_globe_camera`, the poses and all of Avian. The key list must be recorded again on game pages, because the game's own materials add keys.

### 5. Light and exposure

`equip_camera` turns on HDR and the planet's tone map for the game camera. Under them the game's base colours must keep their look: multiply the sun by the planet's exposure, not the materials, and judge it by a capture of the same match in both builds. The two renderers need not match pixel for pixel, but a unit must stay as readable in one as in the other. UI is drawn after the tone map and is unchanged. `writes_output()` of the tone map needs one camera writing alone; the game has one 3D camera and the UI on it, which has to be tested.

### 6. Vegetation

`VegStreamPlugin` places plants anywhere on the globe. It needs a mask: a disc (centre direction, radius) in `VegSource` that placement skips, sent to the pump workers in `worker_configure`, with a test that no record lies inside the disc and that records outside it are bit-identical to the unmasked ones. The game's own trees remain engine units.

### 7. Page and workers

- `web/pump-worker.js`: take the glue's address from its first message instead of importing `bevy-jayzee-wasm.js`.
- `web/wasm-boot.js`: move `startPumpWorkers` and `__planetAsset` into `web/planet-host.mjs`, imported by both pages.
- `web/game/renderer.mjs`: when the renderer is `webgpu`, compile the module once and share it with the workers. The match starts without waiting for the planet, and the workers start after the first drawn frame.
- `wasm-game/src/lib.rs`: export the `worker_*` functions and the page's job functions, which `crates/planet` provides.
- `scripts/make-game-bundle.mjs`, `scripts/game-wasm-build.sh`: carry `planet-host.mjs`, `pump-worker.js` and the packs.

### 8. Download

| File | Size |
| --- | --- |
| `planet-trees.bin` | 13.2 MB |
| `planet-terrain.bin` | 1.6 MB |
| climate faces, sea bias and atmosphere tables, inside the wasm | 2.6 MB |

At 1 Mbit/s the two packs alone take about two minutes. They must be fetched after the match is playable, at low priority, and the peer traffic must keep its share: fetch in ranges and pause while the transport reports loss. Until they arrive, terrain draws with its plain colours and trees are absent. Raise the `webgpu` limits in `scripts/wasm-size-budget.json` by the measured growth, with the reason in the commit, and add the packs to it. The `webgl2` limits do not change.

### 9. Checks

- `scripts/game-wire.sh` still passes for both pairs: equal hashes with the planet on one side only.
- `scripts/check-terrain-holes.sh` gets a game page as a scenario (holes, overlaps, near ground). The page must publish the planet state JSON.
- `scripts/game-full-match-witness.cjs` on a T4, with and without the environment: the presented p99 of a ten-bot match may not leave the 60 Hz budget the plain build keeps.
- A capture per renderer of one frozen tick, looked at by a person: units readable, no seam at the pad's edge, the horizon right.
- Device loss still ends in the WebGL2 build, which then shows the plain environment.

## Order and risk

1. The `crates/planet` move, with viewer images unchanged (0 px).
2. `MapRoot`, with the plain environment and an identity frame: the game must look the same, and picking must work.
3. Terrain, sky and light, with no vegetation, on one GPU.
4. Page, workers and packs.
5. Sea, then vegetation with the mask.
6. Shared clock, budgets and witnesses.

The largest risks are the map frame (2), because every place that reads world coordinates in `scene.rs` is affected, and the main-thread time of the planet beside the game's own frame (3), which is unmeasured.
