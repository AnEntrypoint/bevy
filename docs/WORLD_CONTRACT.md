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

Facts for later edits are in `AGENTS.md`, "Living world".
