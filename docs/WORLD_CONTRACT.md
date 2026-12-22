# World contract

`crates/world` (`jayzee-world`) holds all shared world state. It has no Bevy, GPU, browser, clock or file access. Bevy code reads it and draws it.

## Rules

- Authoritative state is integer or fixed point, iterates `BTreeMap` or index order, and changes only in `LivingWorld::step` from events ordered by `WorldEvent::order()`. No float, `HashMap`, `Instant`, frame time, camera or quality tier enters it.
- Clock functions (sea, tide, wind, weather, sway) are pure functions of seed, tick and place. They use the `libm` crate, never `f64::sin`. Each has a WGSL twin under `crates/world/src/wgsl/`, whose constants a test compares with the Rust ones. The CPU form is the truth.
- Units: millimetres, 16 ticks per second, Q16 turns for yaw (65536 is one turn), Q10 unit vectors (1024 is 1).
- `Place.face`, `u`, `v`: the cube face and axes of `crates/planet/src/planet_lod/quadtree.rs`, in millimetres of arc from the face's minimum corner. A flat map uses face 0. Face edges are walls for sand and flood.
- Body-local coordinates are millimetres from the shape's root, y up, before yaw.
- Wireweave is unchanged. Everything here is payload carried by its existing `send`, `broadcast` and `sendUnreliable`.
- Source has no comments. Facts the code cannot express go in this file.

## Module signatures

```rust
material: pub struct Material { name, bole: bool, fibre: bool, density, toughness, along, across, brittle, fibrous, moisture, flammability, ignition, fuel, hold: i32, face, late, bark: [u8; 3], ring, rays, bundle, grain: i32 }
          pub const MATERIALS: [Material; 8]
breakage: pub struct Broken (regions, pieces, cracks, notches, strikes); Broken::new(key: BodyKey, material: u8) -> Broken
          pub fn strike(&mut self, shape: &Shape, fire: Option<&Burn>, point: [i32; 3], direction: [i32; 3], energy: i32, tick: u64, wind: WindQ) -> Option<Blow>
          pub fn support(&mut self, fire: Option<&Burn>, wind: WindQ, tick: u64) -> Option<Split>
          pub fn pieces(&self) -> &[Piece]; Piece { clips, anchored, fell_tick: Option<u64>, towards: [i32; 3] }
          pub fn pose(piece: &Piece, shape: &Shape, tick: u64) -> PieceQ  (closed form of tick - fell_tick)
          pub fn solid_at(&self, point: [i32; 3]) -> bool
          encode(&self, &mut Vec<u8>), decode(&mut &[u8]) -> Option<Self>   (also on Burn, SandChunk)
fire:     pub struct Burn; Burn::new(shape: &Shape) -> Burn; heat(&mut self, shape, centre: Spot, radius_mm, heat) -> u32
          step(&mut self, material: u8, wind: WindQ) -> u32 (cells burning); wet(&mut self, ...); char_at(&self, point: [i32; 3]) -> i32
          emitters(&self, shape: &Shape, out: &mut Vec<Emitter>)
wind:     pub struct WindQ { pub x: i32, pub z: i32, pub speed: i32 } (Q10 direction along u and v, speed 0..1024)
          pub fn at(clock: WorldClock, front: Front, place: Place) -> WindQ; pub fn field(clock, fraction: f64, front, place) -> [f64; 2] (m/s)
tide:     pub fn level_mm(clock: WorldClock) -> i32
sea:      pub fn height_mm(clock: WorldClock, front: Front, place: Place) -> i32; pub fn surface(clock, fraction, front, place) -> SeaPoint { height, slope, velocity }
weather:  pub struct Sky { cloud, rain, haze, gust: f64 }; pub fn at(clock, front, place) -> Sky
sway:     pub fn bend(clock, fraction, front, place, phase: f32, stiffness: f32) -> [f64; 2]
sand:     pub const CELL_MM: i32 = 125; pub struct Sand (BTreeMap<ChunkKey, SandChunk>, i16 millimetre deltas, 256 x 256 cells)
          dig(&mut self, ground: &dyn Ground, at: Place, radius_mm, depth_mm) ; settle(&mut self, ground: &dyn Ground) -> usize (cells moved, integer repose, volume kept exactly)
          delta_mm(&self, at: Place) -> i32; height_mm(&self, ground: &dyn Ground, at: Place) -> i32; changed(&mut self) -> Vec<ChunkKey>
flood:    pub fn water_mm(sand: &Sand, ground: &dyn Ground, clock: WorldClock, at: Place) -> Option<i32> (holes joined to the sea fill to the tide)
walk:     pub struct Walker { spot: Spot, velocity: [i32; 3], yaw_q16: i32, grounded: bool }
          pub fn step(walker: &mut Walker, wish: Wish, world: &LivingWorld, ground: &dyn Ground, shapes: &dyn Shapes)
buoyancy: pub fn lift(points: &[[f32; 3]], world: &LivingWorld, ...) -> Force  (input to host-owned Avian bodies)
state:    pub struct LivingWorld { pub clock, pub front: Front, pub sand }; bodies through has_bodies, is_broken, is_burnt, broken, burn_of, bodies, fires, has_fallen, needs (resting bodies stay encoded)
          new(seed: u64); step(&mut self, events: &[WorldEvent], ground: &dyn Ground, shapes: &dyn Shapes) -> Vec<Happening>
          chunk_hashes(&self) -> Vec<(Part, u64)>; hash(&self) -> u64; encode_part(&self, Part) -> Vec<u8>; adopt_part(&mut self, Part, &[u8]) -> bool
          snapshot(&self) -> Vec<u8>; restore(&[u8]) -> Option<LivingWorld>
          Part::{Clock, Sand(ChunkKey), Body(BodyKey)}; Happening::{Chipped, Cracked, Split, Fell, Lit, BurntOut, Dug} for cosmetics and sound
stream:   ordered per-tick byte blobs over an unreliable channel, used by the game's orders and by world events alike
          pub struct TickSender; new(first_tick); push(tick, Vec<u8>); join(peer, from_tick); leave(peer); on_ack(peer, &[u8]); packet(peer, now_ms: f64) -> Option<Vec<u8>> (at most 1100 bytes)
          pub struct TickReceiver; new(next_tick); accept(&[u8]) -> Result<(), &'static str>; next(&mut self) -> Option<(u64, Vec<u8>)> (strictly in order, never skips); ack(&mut self, now_ms) -> Option<Vec<u8>>; behind(&self) -> u64
          pub struct Uplink / UplinkReceiver: a client's numbered requests, repeated until acked, applied once
          pub struct SharedClock: offset from the lowest-delay sample of the last 32, slews at most 5%, steps only on first join
lossy:    pub struct Profile { delay_ms, jitter_ms, loss, burst, duplicate, reorder, bytes_per_second, cuts }; const GOOD, LOSSY, AWFUL, THIN, FLAP, MEASURED (docs/NETWORK.md of the beach)
          pub struct LossyLink::new(seed: u64, profile: Profile); send(now_ms, Vec<u8>); arrive(now_ms) -> Vec<Vec<u8>>
```

## Owners in the first wave

| Writer | Files |
|---|---|
| fields | `crates/world/src/{wind,tide,sea,weather,sway}.rs`, `crates/world/src/wgsl/`, the clock uses in `crates/planet/src/planet_water` and `crates/planet/src/planet_veg` |
| matter | `crates/world/src/{material,breakage,fire}.rs` |
| land | `crates/world/src/{sand,flood,walk,buoyancy}.rs` |
| state | `crates/world/src/state.rs`, `crates/world/tests/world.rs` |
| stream | `crates/world/src/{stream,lossy}.rs`, `crates/world/tests/lossy.rs` |
| game net | `src/net/`, `src/shell/{plugin,rules,lobby}.rs`, `web/shell/`, `web/game/net.js`, the transport part of `wasm-game/src/lib.rs` |
| game gpu | `wasm-game/Cargo.toml`, `web/game/index.html`, game build scripts and the game workflows |
| planet room | `crates/planet/src/planet_living/`, `wasm-viewer/`, `web/planet-room.mjs`, `web/wasm-boot.js` |
| shore | `crates/planet/src/planet_shore/` |
| matter view | `crates/planet/src/planet_matter_view/`, and the hide hook in `crates/planet/src/planet_veg/` |
| sand view | `crates/planet/src/planet_sand_view/`, the dug-sand hooks in `crates/planet/src/planet_lod/` |
| soft things | `crates/planet/src/planet_soft/` |
| bodies | `crates/planet/src/planet_bodies/`, `crates/world/src/bodies.rs` (add its module line to lib.rs) |
| flora and sky | `crates/planet/src/planet_veg/` except the hide hook, `crates/planet/src/planet_sky/`, vegetation and sky shaders in `assets/shaders/planet/` |
| kaggle check | `scripts/kaggle/`, `scripts/run-probe.cjs`, `scripts/check-present-floor.sh`, `scripts/check-terrain-holes.sh` |

Cargo manifests of the root and `wasm-viewer`, all lock files, `AGENTS.md` and `crates/world/src/{lib,clock,event,hash,place}.rs` belong to the orchestrating session.

## Facts to check in the verification pass, then move to AGENTS.md

Written on 2026-12-22 from the writers' reports. No build or test had run when they were noted.

### World crate

- `step` applies only events stamped with the current `clock.tick`, then advances it; a repeated (actor, seq) counts once. A part is adopted only at the tick it was encoded; an empty part encoding means default.
- Fire steps every 3 ticks and spreads every 12; support runs every 16 ticks while a body burns and every 64 in high wind on bodies still in one piece. Caps: 128 burning, 8192 broken bodies, 8 MiB encoded for new bodies and 10 MiB for known ones; `Gate::admit` refuses aloud.
- Resting cold bodies are kept encoded; the decoded cache (4 MiB) never affects the hash. `needs()` must be resident on every peer before each step.
- `Shapes::near` finds only bodies on the face of the place it is given, so a search that may cross an edge also asks `walk::edge::neighbours`. Walkers find fallen bodies through `LivingWorld::bodies`; `LYING_REACH_MM` (30 m) must exceed the tallest tree times its largest scale plus its slide.
- Sand: at most 96 tiles settle per tick, in rounds held in two bitmaps per chunk that are hashed and encoded. Dry repose 66 mm per cell, wet 38; wet below 380 mm. A chunk may exist with bitmaps and no moved sand. `Ground` returns `OFF_FACE_MM` past the far face edges.
- Waves use cube-face metres and phases computed in f64 from unwrapped seconds. Wind and weather are 3D noise over the unit direction, turned about `wind::AXIS`. `sea::RADIUS_M` is 63.6 km and fixed.
- `weather::Front` eases over 256 ticks and carries the blend held at the change. Drawing reads the front from `WorldClockNow`, never from `LivingWorld.front`: a lagging guest draws its own easing.
- (u, up, v) is left-handed on planet faces; `bodies::Level` is right-handed.
- Soft things use body key tag 3; a strike on one is a happening only, neither stored nor hashed.

### Planet room

- Rooms need `?relay=`, the same `?seed=` on every page and one `?role=host`; `pose=` disables play. World hashes are compared every 64 ticks and differing parts repaired. A guest keeps its first host by key.
- Traffic per peer stays within 1400 payload B/s; loose bodies use what is left, at most 400 B/s, and only the newest loose packet is kept.
- Host bodies live in one private Avian world with one collision layer per yard; yards merge into the lower lane before their bodies can touch. `GlobeBody` is not used for them, because `settle_bodies` forces it upright. `Collider::heightfield` matches its documented axes only for square grids.
- A hidden tab runs frames from a worker timer every 40 ms.
- Modules register shaders with `pipeline_budget::warm_in_play`; an absent optional shader does not hold the page back. Keys that depend on Bevy's specialization are recorded with `?recordshaders=1` into `crates/planet/src/planet_play_shader_keys.txt`; the scene must show a figure (levels near and far), a barrel casting a shadow, dug sand, a fire and a soft thing.

### Drawing

- Shore: `SPLICES` in `crates/planet/src/planet_shore/source.rs` and in `crates/planet/src/planet_sand_view/material.rs` rewrite exact shader lines; a changed line turns the feature off or fails its test. Kernel edits in the shore and soft solvers are mirrored in their `twin.rs`.
- Shore textures exist only near a coast and are freed 10 s after it is gone. `planet_sand_view` is the only caller of `ShoreSand::follow`.
- Cut meshes and dug patches replace the old drawing only once they are on the GPU.
- A jelly's material needs `ScreenSpaceTransmission` on the camera.

### Live game

- Lobby state after 0xF0: u8 seat count, u8 pack (0 moba, 1 bota), then the older layout; hero codes index that pack's roster plus 1. A player action is 0xA0, u8 pack, action. 0xE0 and 0xE1 are gone: presence comes from the transport.
- Kinds 8 to 15 are new (ticks, acks, asks, snapshot parts, dropped orders). A late joiner replays the recording. Orders more than 2 s later than the link's usual trip are dropped with a notice when they are attacks, casts or items; late moves give way to newer ones.
- `load_pack` refuses a pack whose hash is not the build's. Neither pack is inside the wasm.
- Fountain health above 32,767 is stored wrapped; read it with `health_held` or `shown_health`.
- Bots shop by item name at catalogue cost and may only target what they can attack: two departures from `bot_lib.lua`.
- Humanoid models without clips are retargeted from `humanoid_clips.bin`; joints above 256 fall back to procedural motion.
- Bevy handles a press a frame later, outside the browser's gesture, so the clipboard write happens in the page's click handler.
- Each game build has exactly one of the features `gpu` and `gl`, because Bevy ignores WebGL2 when WebGPU is on.

### Checks

- Kaggle's headless Chrome often gives its first page no WebGPU adapter: `run-probe.cjs --adapter` tests only that, machine faults print `ENVIRONMENT` and exit 4, and `check.mjs` exits 3 for them and 1 only for a completed step that failed.
