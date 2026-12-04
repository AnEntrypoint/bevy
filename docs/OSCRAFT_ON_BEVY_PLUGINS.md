# oscraft on Bevy: plugin skeleton and wireweave bridge

Status: design, 2026-11-30. Owner direction D11 to D14 in specs/oscraft-on-bevy.md. No code in this doc is merged yet; it fixes the shape so oscraft can port duel-routes into it first.

## 1. Plugin skeleton

One Bevy plugin per game. The game's crate module holds its rules, data and schedule; the host plugins are shared.

```
src/games/mod.rs              pub mod duel_routes; (later moba, bota, ...)
src/games/duel_routes/mod.rs  pub struct DuelRoutesPlugin
src/games/duel_routes/data.rs  .osd, .tsv and attribute rules -> Resources (loaded at startup)
src/games/duel_routes/rules.rs Lua rules -> FixedUpdate systems
src/games/duel_routes/hash.rs  state hash over f32 bit patterns (oracle, D14)
src/host/mod.rs               GameHostPlugin: tick clock, orders, replay driver, hash log
src/net/mod.rs                WireweavePlugin: the bridge below
```

Schedule, one fixed tick at 16 Hz (D15: oscraft runs duel-routes at 16 Hz, so the plugin uses `Time::<Fixed>` at 16 Hz, `fixed::TICK_HZ`):

| Set (FixedUpdate, in order) | Contents |
|---|---|
| `GameSet::Orders` | apply this tick's orders (local input, or the remote orders the host stamped for this tick) |
| `GameSet::Rules` | the game's rules, one system per Lua rule file, in the order the Lua ran |
| `GameSet::Physics` | Avian movement and collision, where the Lua did spatial work by hand |
| `GameSet::Hash` | state hash for this tick, written to the hash log |
| `GameSet::Net` | drain the outbox to the bridge, fill the inbox for the next tick |

Data stays data. .osd and .tsv load into resources once; rules read them, never edit them. Attribute rules (duel: `attr_rules.txt`) are a resource too.

Avian is used only where the Lua did spatial work. Gravity-free game logic (economy, timers, abilities with no movement) is plain systems, not physics bodies.

Authoritative state is fixed-point, not f32 (D15, specs/oscraft-on-bevy.md). Integer and Q16.16 values (`src/games/duel_routes/fixed.rs`, type `Fix`) are ported verbatim from oscraft's sim. Avian and f32 are presentation only, or collision queries whose results are quantised back to `Fix` before they touch state.

**State hash (D14, D15).** The plugin's hash is oscraft's: FNV-1a 64 (offset `0xcbf29ce484222325`, prime `0x100000001b3`), integers little-endian at their own width, and the same fields in the same order as `Sim::state_hash` in `oscraft/rust/crates/sim/src/hash.rs`. The primitives are `bytes`, `i32s`, `u32s`, `u64s`, and `src/games/duel_routes/hash.rs` already uses the same FNV-1a byte step. What it does not yet have is the field list. The current skeleton hashes its own state (seed, data files, orders, tick), so it is not oscraft's hash, and the replay oracle cannot pass until oscraft's rules supply every hashed field in oscraft's order. oscraft's conditional sections (for example, the item lock and counter blocks, which hash only when non-zero) are part of that order and must be ported as written.

## 2. Bridge API

Rust and JS share one frame format over one wireweave `DataSession` per match.

**Frame format (binary, little endian):** `kind: u8`, `tick: u64`, `payload`. Kinds:
- `0x01 HELLO`: protocol version, role (host or client), game id.
- `0x02 ORDERS`: orders issued for `tick` by one player (host re-broadcasts all players' orders for each tick).
- `0x03 HASH`: state hash after `tick` (u64). Clients compare it with their own.
- `0x04 SNAPSHOT` (later, S5): a delta or full state for interest management.

**Rust exports (wasm-bindgen, in `src/net`):**
- `net_init(namespace: &str, role: &str)`: creates the net resource.
- `net_push_frame(peer: &str, bytes: &[u8])`: JS calls this for every `data` event from wireweave. Frames are queued, then drained at `GameSet::Net`.
- `net_peer_open(peer: &str)` / `net_peer_close(peer: &str)`: from the `peer-open` and `peer-close` events.
- `net_set_sender(f: js_sys::Function)`: JS registers `f(peer: string | null, bytes: Uint8Array)`. `peer` null means broadcast. Rust calls it from `GameSet::Net`.

**JS side (`web/wireweave-bridge.js`, not yet written):** creates `createDataSession({ fsm, xstate, relayPool, auth, namespace })` from wireweave, forwards its events to the `net_*` exports, and sends with `session.broadcast` or `session.send`.

**Host and clients:** the host is the browser page running the Bevy wasm build (D13). The host stamps orders with a future tick, broadcasts them, and runs the rules. Clients run the same plugin, apply the host's orders at their stamped tick, and send their own orders to the host. Each side logs its hash per tick and sends HASH frames; a mismatch is a failed witness.

## 3. Witness (S2')

One host and two browser clients, one match, local relay, wireweave data channels. The pass condition is that all three hash logs agree at every tick, and that the duel-routes hashes match oscraft's table (D14, `scenarios/duel-routes/replays/duel-routes.hashes`).

## 4. Open items, in order

1. oscraft inventories duel-routes' Lua (rules, data files, order of execution) and writes the rule list the plugin follows.
2. Bevy writes `src/games/duel_routes` with the data loaders and the hash, against the existing `src/rts` sim pin until the port is done.
3. The bridge: `src/net` and `web/wireweave-bridge.js`. Needs wireweave bundled for the browser page; not yet checked that its `DataSession` runs in the wasm page without a bundler change.
4. The local relay for the witness. Not yet checked which wireweave relay the witness will use.
'

## Host per-tick order (derived from piccolo_host.rs advance and replay lib.rs step)

Derived once from the host code; bevy'\''s moba scheduling must follow it as a whole.

Per step N:
1. sim tick: the sim advances to tick N (recorder.tick or sim.tick).
2. collect(): gathers this tick'\''s events into pending.
3. dispatch(): destination requests (on_march), casts, hits (on_hit), fired. Commands these push go to sh.cmds and apply in step 6 of the same step.
4. pending events in order: spawned (on_spawned), attacked (on_attacked, only if alive), died (on_died, then on_unit_died), region enter/leave, player join/leave.
5. run_systems hooks, module order.
6. apply_commands(): sh.cmds applied; recorded at tick N (the sim'\''s tick at apply).
7. fire_timers hooks, module order.
8. on_tick hooks, module order. Natives that mutate the sim directly (chase_set, issue_order) apply at once; pack commands (attack_move, spawn, and the rest) go to sh.cmds and apply in step 6 of step N+1.

Replay (replay lib.rs step): before each sim tick, every recorded command with tick <= sim.ticks() applies, in recorded order.

Bevy against this order:
- bevy'\''s on_tick runs flush(queued) first, after the engine tick, before timers and the on_tick modules. That matches step 6 for pack commands queued in on_tick.
- Gap: the host runs on_march and the hit handlers in step 3, before pending events and step 6, so their commands apply in the same step. Bevy'\''s march::on_tick runs in step 8 and queues, so its attack-move lands one step late. Not yet fixed.
- Gap: the host runs run_systems before step 6. Bevy has no run_systems equivalent.

Open, unresolved: unit 133 dies in step 427 on both sides, and the replay'\''s am 133 (recorded at 427) applies without refusal, while bevy'\''s flushed am 133 at the same tick is refused. This order alone doesn'\''t explain it: the replayer applies a command at tick T after sim tick T, as the host does, which would refuse the am. Needs a sim-side trace of the AttackMove apply for unit 133 at ticks 426–428.
'

## S5 ten-seat fan-out, measured against the S5 baseline

Run: scripts/bridge-fanout.sh with 10 clients and 10 seats, 1280 ticks, the duel scenario, exclusive gate window (s6/full4, tree cbad489, wasm built 2026-12-04 19:39 from oscraft e6272ab4). Headless Chromium with software GL; the check is scripts/bridge-fanout-check.cjs, which reports FANOUT PASS.

| measure | this run (2026-12-04, bridge in headless Chromium) | S5 baseline (2026-12-01, oscraft sim at dac9889, 12-core container) |
| --- | --- | --- |
| clients and ticks | 10 clients, 1280 ticks | 10 clients, 1280 ticks (stress recording 1544dbf) |
| oracle and state agreement | 0 host or client mismatches; host and 10 clients agree on every hash and view; oracle rows 1281 | not recorded in the queue |
| host tick mean | 3.385 ms | 20.7 ms |
| host tick p99 | 18 ms (upper bound, 1 ms histogram) | 42 ms |
| host tick max | 29.0 ms | 57.7 ms |
| ticks over the 62.5 ms budget | 0 of 1280 | not recorded in the queue |
| bytes per client per second | 448 to 454 (check budget 1510) | 8,756 to 10,826 (budget 20,480) |

The two rows are not the same measurement. This run's byte figure is the check's bytes per record times 16, and its budget is the check's 1510; the S5 figures use the queue's 20,480 budget. The host tick numbers come from different hosts (this is a wasm sim in a browser, S5 is oscraft's native sim), so the gap in tick time is not a like-for-like speed-up. What this run does establish is the S5 gate on this tree: every client and the host agree on every tick, and the host stays inside the 62.5 ms tick and the bytes budget.
