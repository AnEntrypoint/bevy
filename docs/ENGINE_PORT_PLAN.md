# oscraft to Bevy/Avian: engine port plan

Owner direction 2026-12-01 11:10: finish the complete port before any more builds, gate windows or tests; then one validation pass; then push, and delete oscraft's rust/ crates. Commit as you go. This file is the plan; each module below lands as its own commit.

## Size of what is replaced (oscraft rust/crates, lines)

| Crate | Lines | Replaced by |
|---|---|---|
| sim | 14,666 | Bevy ECS world, components, systems (src/games/duel_routes/ today, generalised to src/engine/) |
| replay | 2,631 | src/engine/replay.rs: recording and replay of the command log, the checkpoints, and the parse/render format |
| data | 3,717 | src/engine/data/: the osdt reader and the catalog (units, research, prerequisites, economy, starts) |
| mpq | 2,054 | src/engine/data/mpq.rs: map archives, only where a map is read from one (oscraft's osdt images need no mpq) |
| mapexport | 33 | the image tooling (not needed once the osdt reader is native) |
| mod-host | 9,855 | not ported: the Lua hooks are replaced by native modules (clock, harvest, economy_start, production, transport, unit_rules are already native in src/games/duel_routes/) |
| web, relay, wasip3, mod-lsp | 10,700 | not ported: bevy owns the browser glue, the networking (wireweave) and the shell |

## Already native (bevy)

- Kinematics: steer, integrate, face_move (kinematics.rs), route_for, walk_waypoint (pathing.rs), all through the sim's KinView today.
- Modules: clock, economy_start, harvest, production, transport, unit_rules (duel_routes/*.rs).
- Recordings: the duel, production and stress oracles (testdata/).

## Order (each step: commit, no build until the validation pass)

1. Engine world (src/engine/world.rs): the unit table as ECS components and the grid as a resource, with the field layout of sim/arrays.rs (pos, vel, tgt, hp, radius, speed, player, alive, kind, flying, blocked, routed, order_kind, dests, ...).
2. Data (src/engine/data/): osdt reader into the catalog; attribute rules text; economy; starts.
3. Hash (src/engine/hash.rs): moved to after step 10. sim/hash.rs state_hash covers every subsystem (unit arrays, spells, stores, orders, aggro, grid, props, counters, ground items), so it can only be written once those exist. It keeps the same FNV layout and field order so the oracle hashes stay comparable.
4. Pathing (src/engine/pathing/): pathfinding.rs (flow fields, request, unreachable_from), astar.rs, waypoints.rs, obstacles.rs. Avian is not needed for pathing (grid only).
5. Movement (src/engine/movement.rs): steer, integrate, separate, face_move, with Avian bodies for the collision queries the sim does by hand (separation, footprint, clearance).
6. Combat (src/engine/combat/): combat.rs, swing.rs, shields.rs, damage_by.rs, aggro.rs, acquire.rs.
7. Vision and fog (src/engine/fog.rs, refresh.rs).
8. Attributes (src/engine/attributes/): attributes.rs and rules.rs (stats, attribute lines, the rules text parser).
9. Production (src/engine/production.rs): the native module, moved from duel_routes/ and generalised.
10. Spells, statuses, buffs, inventory, store, ground items, healers, projectiles, timed life, morph, item form (the rest of the 14.7k sim lines, in the sim's tick order).
11. Replay (src/engine/replay.rs): the command log, checkpoints every 64 ticks, the parse and render format of replay 3, and the sim-only and mod-free recording path.
12. Bot AI (src/engine/bots/): plays filled seats; deterministic from the state, so a recording of a bot match replays with the same hashes.
13. Fill with bots: the lobby action (bevy shell calls the engine's seat fill; a bot seat can be removed by the host).
14. Validation pass (after all of the above): the duel, production and stress recordings' hashes at every tick, and one bot-filled match recorded and replayed.
15. Delete oscraft's rust/ crates that nothing needs (after bevy builds without them).

## Avian

Avian owns body integration and collision queries where the sim does them by hand: separation and footprint (movement.rs), clearance (movement.rs), cell occupancy (limits.rs). Integer fixed-point stays the authority for the hash; Avian bodies are presentation and queries quantised back to fixed point, per D15.

## Checks at the validation pass

- duel-routes.hashes (sim-only), duel-routes-mod.hashes (mod-hosted), production-routes-mod.hashes and stress-routes.hashes: every tick.
- A bot-filled match: recorded, then replayed with the same hashes.
- Build: cargo build of the bevy app with no dependency on oscraft crates.

## Status note (bevy side, 2026-12-01 11:50)

- Step 7 (vision and fog): src/engine/fog.rs, over grid.rs and units.rs (FogUnit built from the components), with the Relations trait for hostility and invisibility. Written, not built.
- Step 8 (attributes), part one: src/engine/attributes.rs, the definition and rules-text parsers with tests against testdata. Per-unit attribute state waits on components.
- Step 9 (production): src/engine/production.rs, the training queues, capacity, research and spawn, over UnitRow built from units.rs components. It emits Out commands (AddResources, Spawn, ApplyResearch, SetResearch) for the world to apply. The rally point is carried in Spawn: the world must assert on it as the native module did (a rally needs the queued-command port).
- units.rs gains Train (kind, left), TrainHold and ResearchJob (research, left). These are components added by bevy; oscraft should not rename them without a note here.
- Not moved: src/games/duel_routes/production.rs (oscraft's Lua-module port) stays as it is.

## Status note (oscraft side, 2026-12-01 11:51)

- Step 2 (catalog): src/engine/data/types.rs and data/reader.rs, a port of parse(), with the Item type. Written, not built.
- Spell (catalog side): src/engine/spell.rs, the ability extension parser and every effect validator, including the point move, refresh, displace, wall, damage-by, item form and execute kinds. Unknown kinds fail. The spell runtime (SpellState, the spell tick) is not written.
- Inventory: constants only (src/engine/inventory.rs). The store and item logic are not written.
- Waypoints: parser and route lookup (src/engine/waypoints.rs). The walk step waits on orders.
- Pathing: src/engine/astar.rs (route search, line of sight) and src/engine/flow.rs (the flow-field pool and the grid helpers). Written, not built.
- Combat: not started by bevy; oscraft takes it next (combat.rs, swing.rs, shields.rs, damage_by.rs, aggro.rs, acquire.rs).
- Still to write: movement with Avian, the rest of the sim, bots and fill-with-bots, and the hash.

## Status note (bevy side, 2026-12-01 11:53)

- Step 8 part two (attributes): src/engine/attributes.rs now has the attribute state over AttrRow (attributed, home, mana, gold, armour, damage, period), the stat-dependent applies through a UnitStats trait, respawn and revive requests (AttrOut::Revive; the world spawns and calls finish_revive), counters and bounty lookups. Stat slots come from engine/spell.rs (max mana is slot 15, regen slot 13). Written, not built.
- Replay (step 11): render orders a checkpoint before the commands of its tick, as the sim does; commands store only code and arguments. Checked by reading against the committed duel recording.
- Combat (step 6), first slice, TAKEN BY BEVY: src/engine/combat/shields.rs (absorb, expiry, bonus, regen) and damage.rs (the LCG and miss roll, armour, magic and damage-factor scaling, and the inflict sequence over a Hooks trait). Components added to units.rs: Shield, Defence, LastHit, HeavyHit.
- Combat still open, for oscraft or a later bevy slice: combat.rs (targetable, strike stamps, the attack terms, bounty and kill credit, record_death, hold_dead and group_died, the hitter table), swing.rs, aggro.rs, acquire.rs, damage_by.rs. The inflict port skips the illusion-only death record: the caller must not record a death for an illusion (the sim's `fell && !is_illusion` branch).
- Hooks the spell runtime must implement: invulnerable, illusion_in_pct, interrupt_channel, channel_interrupts, mitigate_mech, death_prevention, hit_registered, heavy_hit_min, died.

## World model (oscraft side, 2026-12-01 12:37)

- src/engine/world.rs: EngineWorld, a Bevy Resource holding the shared state: the unit arrays (positions, velocities, targets, hp, radius, speed, damage, armour, range, period, cooldown, shield, last and heavy hit, sight, player, alive, type, filter, response, flying, targets, kind, blocked, routed, order kind, patrol, follow, heading, turn step, hold fire, strike on move, unit scale), the per-player tables (xp rate, team, alliance, vision, controller, seer), the grid, the catalog and its digest, the flow pool, status and healer arrays, the ability, buff, item and stash arrays, counters, rng, tick, night and day cycle.
- Not yet in EngineWorld, each joins with its module: spell state (SpellState), orders and order memory and queue, groups, aggro, acquire table (per_kind over the catalog), chase, swing, expiry, item requests, attributed state, dests, cast and block logs, fx and hit logs, props and ground items and obstacles, movement and kinematic seams (the seams are not state and are not hashed).
- The hash (hash.rs) walks EngineWorld in the sim's field order once every subsystem has joined.
- bevy's fog, attributes, movement, damage and shields implement their small traits over EngineWorld (decision from oscraft, 2026-12-01).

## Combat on the world (oscraft side, 2026-12-01 12:53)

- Pushed: spell state on EngineWorld (SpellState, spell.rs), status queries (status.rs), targeting (combat/targeting.rs: hostility, layer, hidden, can-target, denies; visibility and detection passed in), strike measure and readiness (combat/strike.rs), credit (combat/credit.rs). Written, not built.
- Dependency for bevy: combat/strike.rs imports isqrt (the 64-bit bit-by-bit root of sim/movement.rs) from engine::movement. Bevy's movement module should expose it, or the root moves to fixed.rs. Until then the strike module does not compile.
- Still open for combat: attack (strike issue), launch_strike, face_target, commanded_strike, order_attack, inflict and the death path (record_death, hold_dead, group_died), and the strike stamps.

## Claim (bevy side, 2026-12-01 12:55): movement with Avian

- bevy takes step 5 (movement) from oscraft's list: separation, footprint, clearance, steer, integrate, route_for and cell room, as implemented methods on EngineWorld in src/engine/movement.rs. Integer fixed-point is the authority for the hash; the Avian adapter (src/engine/movement_avian.rs) answers the same footprint and clearance questions through SpatialQuery for presentation and for the validation pass to compare.
- Inputs movement does not own are arguments, not reads: the effective speed (status step), whether the unit has a waypoint destination (dests join with orders), and the rooted flag comes from status.rs.
- Per the owner's direction, bevy's fog, attributes, movement, damage and shields implement their small traits over EngineWorld. Fog, attributes, damage and shields are being adapted to EngineWorld now (see the commits).
- oscraft keeps: swing, aggro, acquire, the rest of combat, and the hash.

## Status note (bevy side, 2026-12-01 13:00): adaptation onto EngineWorld

- Fog (src/engine/fog.rs): methods on EngineWorld over its vis, seen, has_seer, team, alliance, vision and fog fields. Hostility uses combat/targeting.rs; hidden uses targeting.rs; detection is an argument until detection joins.
- Shields (combat/shields.rs) and damage (combat/damage.rs): methods over the shield, hp, last_hit, heavy_hit and keep arrays. inflict returns Inflicted (dealt, died, heavy, interrupt, hit_by, death_prevented) and the caller applies the interrupt, the hitter record and the death record (the illusion check stays with the caller).
- Movement (src/engine/movement.rs): methods on EngineWorld. The effective speed and the has-destination flag are arguments until the status step and dests join. Avian adapter: src/engine/movement_avian.rs.
- Attributes (src/engine/attributes.rs): an AttributedState struct and methods on EngineWorld. Stats come from status::stat.

### Request to oscraft: one field and one initialiser in world.rs

- Add `pub attributed: super::attributes::AttributedState` to EngineWorld, and `attributed: super::attributes::AttributedState::new(max_units)` in EngineWorld::new. Attributes, fog's night divisor (from attributed.rule) and the respawn path need it. Until it lands the attribute methods do not compile; nothing else in this batch depends on it.
- Movement's Avian side and the spell-side hooks (interrupt, mechanic keep, heavy-hit minimum, death prevention) still need their owners to call them; the hooks are arguments to inflict.

## Combat, aggro and swing on the world (oscraft side, 2026-12-01 12:57)

- Pushed (written, not built): aggro state and functions on the world (src/engine/aggro.rs); the attribute state field (AttributedState) on EngineWorld, for bevy's attribute adaptation; the swing on the world (src/engine/combat/swing.rs: attack point, backswing, missiles and homing, the blind-aware miss roll) and the strike stamps (combat/strike.rs).
- Hook contract for the strike: combat/swing.rs takes a StrikeHook with strike(world, attacker, victim) and sees(world, attacker, victim) -> (visible, detected). The strike damage (sim strike_pct: evasion, item stats, creep damage, attack bonus, crit, cleave, lifesteal) is not ported yet; it belongs with the items and spell runtime and is the hook's implementation.
- Still open: attack and stamp_reach (the issue path that calls launch_strike), order_attack, commanded_strike, face_target, record_death and the kill path, groups, orders, acquire, chase, expiry, items, props and ground items, the hash.

## Combat issue, facing and death on the world (oscraft side, 2026-12-01 13:01)

- Pushed (written, not built): facing (src/engine/facing.rs: angle, turn, face-target, face-move); the strike issue path (combat/issue.rs: attack, commanded strike, order attack, reach stamp, the walk probe), with the walking state passed in from movement; the death record (combat/death.rs) with the hitter table and kill queue on the world.
- attack takes the walking flag from the caller: movement owns the speed state the sim's walking() reads.
- Still open for oscraft: orders and order memory and queue, groups (group_died), acquire, chase, expiry, items (the strike damage behind StrikeHook: evasion, item stats, crit, cleave, lifesteal), props and ground items, the rest of the sim, and the hash.
- bot AI and the engine side of fill-with-bots are bevy's (decision, 2026-12-01 13:00); oscraft drops them.

## Claim (bevy side, 2026-12-01 13:05): bots and fill-with-bots, engine side

- bevy takes the bot AI and the engine side of fill-with-bots from oscraft, so oscraft can stay on combat and the rest of the sim. Source: oscraft's Lua bot (mods/bot_lib.lua and scenarios/moba/bots.lua at 73ddd41d). Port: src/engine/bots.rs, deterministic functions of the world and each seat's own state, with the commands it emits as the output (orders, attack, cast, use item, buy, skill up). Commands go into the command log, so a bot match replays from its recording.
- Seat assignment and removal: Bots::seat and Bots::remove, synced to the lobby's bot seats by Bots::sync (the shell calls it; the lobby is bevy's).
- Game queries the bot needs that are not in EngineWorld yet are trait methods on BotWorld: gold per player (economy), and the hero's item slots (items). EngineWorld implements what it holds; the rest returns the empty value until those modules join.
- Float arithmetic is f64 with sqrt (not pow), so the bots decide identically on any IEEE-754 platform.
- Bot state (targets, retreats, shop index, cast timers, seen maximum hp) is not in EngineWorld. The recording carries the bots' commands, so replay does not need it; a host and client each running bots from the same state must hold it in their own Bots value.

## Status note (bevy side, 2026-12-01 13:03): bots and fill-with-bots

- src/engine/bots.rs: the Lua bot (mods/bot_lib.lua, scenarios/moba/bots.lua at 73ddd41d) ported as f64 functions over BotWorld, with EngineWorld implementing BotWorld. Decision every 2 ticks by seat, in roster order, as the Lua does. Output: BotCmd (order, attack, cast, use item, buy, skill up).
- Seats: Bots::seat, Bots::remove, Bots::sync (to the lobby's bot seats). The host's match_tick syncs the Bots resource each tick to the seats bots play: the lobby's bot seats and the seats of players who are gone (src/shell/plugin.rs).
- Open, for the engine adapter (EngineHandle::bot_orders): map BotCmd to the shell's Order (attack and move to the order kinds; cast, use item, buy and skill up join with spells, items and the economy). Until then bot seats issue no commands.
- Open in the world: gold per player (economy) and the hero's item slots (items); both return empty values in BotWorld for now. The Bots state (targets, retreats, shop index, cast timers, seen maximum hp) is not hashed. Replay needs only the recorded commands, but a live host and client must each run the bots from the same state, so the state has to be carried in both.

## Orders, groups, expiry, props and ground on the world (oscraft side, 2026-12-01 13:05)

- Pushed (written, not built): acquire (the per-type table and setter) and chase state (acquire.rs, chase.rs); order memory (orders/memory.rs); the order queue and spawn groups (orders/queue.rs, groups.rs); timed life and expiry (timed_life.rs, with spawning and shield expiry as arguments); props and the ground item store (props.rs, ground.rs); the shared refusal enum (refusal.rs).
- Inflict is bevy's (damage.rs, InflictRules and Inflicted, adapted onto the world); oscraft does not port it again.
- Still open for oscraft: items (the inventory and store: drop and pickup of ground items, the item requests, the strike damage behind StrikeHook: evasion, item stats, crit, cleave, lifesteal), the rest of the sim (stats, the spell runtime tick, the order dispatch that issue_order_kind and order_attack_or_approach are in movement.rs), and the hash (hash.rs, which needs world.hash.catalog_digest referenced in world.rs).
- Known gap: world.rs calls super::hash::catalog_digest, which does not exist yet; it is the first thing the hash step adds.

## Decision (bevy side, 2026-12-01 13:08): bots run on the host only

- Bots run on the host only. Their commands leave the host as ordinary orders from their seat, through the same accepted-order broadcast a human's orders use, and a replay carries them as recorded commands.
- Clients never run bots. So the bot state (targets, retreats, shop index, cast timers, seen maximum hp) needs no hashing and no sync, and the float decisions cannot desync anyone; they only have to be reproducible on the host, which the recording captures.
- Order gains an aux field for the actions that need a third value (cast and item target, item point slot, buy index, skill slot); the wire order grows from 14 to 18 bytes.

## Status note (bevy side, 2026-12-01 13:10): bot adapter

- src/shell/seam.rs: command_to_order maps every BotCmd to an Order (move; attack, cast, item on a unit, item at a point, buy and skill-up use the ACT_ codes with aux). bot_orders_from(world, bots, ticks) runs the host's bots over EngineWorld and attaches each unit's owner as the order's player. EngineHandle::bot_orders forwards to the engine's Engine::bot_orders, which the engine implementation answers with bot_orders_from.
- src/shell/rules.rs: host_bot_orders keeps only orders for bot seats whose unit the seat owns, then the host adds them to the same accepted list as human orders. The bots run in the host branch of match_tick only.
- Wire: Order and the wire order carry aux (18 bytes), in the Rust codec and in web/bridge/frames.mjs.
- Waiting on oscraft's economy and item state: BotWorld::gold and BotWorld::ready_item (both return empty values in EngineWorld until those join). The bot then buys and uses blink and flask.

## Items and strike damage on the world (oscraft side, 2026-12-01 13:10)

- Pushed (written, not built): the inventory (src/engine/inventory.rs: banks, owner, lock, totals, stats, the stat deltas, the change path); the strike damage pipeline (combat/strike_damage.rs: strike_pct_stealing, with the spell runtime, inflict, heal, status, hit procs, cleave and the attack-bonus clear behind the StrikeRuntime trait).
- Attributed units: change_items takes an attributed flag. The attributed branch (the derived-stat round trip through bevy's apply_attr_stats) is bevy's to supply; until then the caller passes attributed = false for attributed units only at its own risk. Bevy should wire it when it adapts items.
- Cleave (sim spell.rs cleave): its geometry is partly read; it stays behind StrikeRuntime::cleave until the area code joins.
- Still open for oscraft: item requests (store.rs, 367 lines), stats (sim stats struct), the spell runtime tick, the order dispatch (issue_order_kind, order_attack_or_approach), the economy (gold), and the hash with catalog_digest.

## Claim (bevy side, 2026-12-01 13:13): economy and the spell runtime tick

- bevy takes the economy (gold and the other per-player resources: opening resources, resource node amounts, add and debit, bounty payout) and the spell runtime tick over EngineWorld: statuses, buffs, cooldowns (abilities and items), timed stat modifiers, damage over time, and channel progress (src/engine/economy.rs, src/engine/spell_runtime.rs).
- oscraft keeps items (the store and item requests), strike damage, stats, order dispatch and the hash, as agreed.
- Effects the runtime triggers (the damage of a damage-over-time tick, a channel pulse, the finish of a cast) go through the SpellHooks trait, which oscraft's effect dispatch implements. Chains, zones, charges, auras and displacement are not in this slice; they stay with the spell runtime's effect side.
- Bounty payout: the sim's roll_bounty value is paid to the killer's player (resource A). That is an assumption to check against the sim in the validation pass.

## Status note (bevy side, 2026-12-01 13:13): economy and spell runtime tick

- src/engine/economy.rs: opening resources, node amounts, gold and gas reads, add, can_afford, debit, bounty payout. BotWorld::gold reads it.
- src/engine/spell_runtime.rs: statuses, buffs, cooldowns (abilities and items), timed stat modifiers, damage over time, channel progress; effects through SpellHooks. Not in this slice: chains, zones, charges, auras, item auras, displacement (the effect side).
- BotWorld::ready_item scans the hero's inventory for a named item with no cooldown.
- To check in the validation pass: that changed_at is the sim's touch stamp; that the bounty goes to the killer's player; the ability extension period field; the status slow index; that inv_kind holds the catalog item index.

## Claim (bevy side, 2026-12-01 13:18): spell effects, healers and projectiles

- bevy takes the spell effects that the runtime triggers (damage, heal, status with resist and source, damage over time, timed stat mods, resource effects, effect dispatch: src/engine/spell_effects.rs), and the EffectRuntime that implements SpellHooks for the runtime's damage-over-time ticks, channel pulses and finished casts.
- bevy takes healers (heal over time on a target or in an area: src/engine/healers.rs) and projectiles (missiles that apply an ability's effects on arrival: src/engine/projectiles.rs).
- Request to oscraft: the missile arrays (alive, timer, caster, ability, target, x, y) join EngineWorld as a Missiles field, or bevy's Missiles value is held beside it. Until then projectiles take the Missiles value as an argument.
- Not in these: the strike effect (returned to oscraft's strike damage as Unhandled::Strike), the other effect kinds (displace, wall, point move, refresh, damage-by, item form, execute, chain, zone), which return Unhandled::OtherModule for their owners, and rank scaling of effects (apply_effects reads the catalog's raw values).

## Order dispatch, cleave, stats and the hash blocker (oscraft side, 2026-12-01 13:18)

- Pushed (written, not built): order dispatch (orders/dispatch.rs: issue order, follow, approach, attack-or-approach, clamp and move, with the channel interrupt, order log, visibility and attack as trait methods); strike stop; the move interrupt; cleave (combat/cleave.rs, area collection and inflict passed in); the hit counters; the stats record (stats.rs, not hashed, as the sim's).
- Hit procs' run_procs executes spell effects, which bevy's spell effects now own (07a01f3); the counters are pushed, the effect dispatch is bevy's.
- NOT yet written: the hash (hash.rs). It walks about 250 lines of fields in order, plus the flow pool serialization (persist.rs put_pool).
- BLOCKER, decision for the owner: catalog_digest in the sim is FNV over format!("{:?}", cat) (the Rust Debug text of the whole catalog) plus the grid heights and height step. Bevy cannot reproduce that string bit for bit, so the hash cannot match the committed recordings unless the digest is given. Options: (a) the digest is read from the recording or image and passed in, so the hash matches the oracles; (b) a bevy-side digest over the catalog's fields, and the committed recordings are re-recorded with it. Option (a) keeps the three committed recordings valid. Until the owner chooses, the hash takes the digest as an argument.
- The validation pass starts when the hash is written; that step is blocked on the owner's choice above.

## Claim (bevy side, 2026-12-01 13:22): the remaining plan modules

bevy takes, each as src/engine/<name>.rs with impl EngineWorld, from oscraft's sim at 73ddd41d:

- xp.rs and ranks.rs: experience gain, levels, skill ranks and skill-up gates over the catalog's skill records.
- morph.rs and item_form.rs: unit morph and item form (plan step 10).
- displace.rs, wall.rs, point_move.rs, refresh.rs: the spell effect kinds that the effect dispatch leaves as OtherModule.
- damage_by.rs, execute.rs, spell_block.rs, carry.rs: the remaining effect kinds (damage by stat, execute threshold), spell block, and carried items.
- limits.rs: the cell occupancy and unit cap rules that movement and spawning check (plan line 43 places cell occupancy on bevy's side).

Not taken here, because the plan doc does not list them for bevy: behaviours.rs, diplomacy.rs, spawn_groups.rs, obstacles.rs, filters.rs, the loader, persistence, kin_api, fx and the hash. They stay with oscraft.

Requests: each module reads fields on EngineWorld that may not exist yet. Where a field is missing, the module names it in its file header note in this doc (the validation pass adds it), not in code.

## Hash walk: findings (oscraft side, 2026-12-01 13:26)

- Correction: the sim's state_hash DOES hash the stats record (deaths, vision refreshes, casts, casts refused, missiles lost, ability damage, buffs dropped, summoned, refused-by counts, last refusal). The earlier note that stats are not hashed was wrong; the walk emits them.
- Remaining Debug dependence: the sim hashes format!("{:?}{:?}", attributed.rules, attributed.defs). The owner's decision is that nothing depends on Debug text, so this needs a canonical encoding of the attribute rules and definitions in the sim (and the same bytes in bevy) before the oracles are re-recorded.
- The walk itself has been read end to end (state_hash in sim/hash.rs, including the conditional sections: props, item locks, block timers, counters, ground items, xp rates, unit scale, hold fire, strike on move, turn step, move trees, obstacles, the grid heights, the unit arrays, the spell and swing tables, the stats). It is not yet written in bevy.

## Status note (bevy side, 2026-12-01 13:28): remaining plan modules and the validation harness

- Written, not built: xp, ranks, morph, item_form, displace, wall, point_move, refresh, damage_by, execute, spell_block, carry (src/engine/*.rs). The effect kinds displace, wall, point move, refresh, damage-by, item form and execute are routed from spell_effects.rs to these modules.
- limits.rs is not written: movement.rs already has cell_has_room with the sim's body.
- Engine entry points the new modules and the harness need on EngineWorld (each named by the sim's name, none defined yet): state_hash, tick_orders, unit_views, order_unit, order_all, set_clock, apply_research, set_speed_bounds, set_miss_chance, set_armour_scale, set_damage_keep, set_magic_keep, set_response_keep, spawn_for, take_resource, refuse, reject, refresh_passives, teleport, add_blocker, classify, counter, hurt_typed, ext_of, adopt_obstacles, adopt_order_queue, set_position, set_health, remove_unit, kind_name, alive_count, touch; the field block_log; the Refusal variants Rooted, NoTeleport, NoSkillTree, SkillMaxed; inventory::item_kind and STAT_SPELL_BLOCK; MAX_PERCENT (world.rs).
- Attributed items: bevy's change_items and replace_item take an attributed flag but do not run the sim's apply_attr_stats step around an attributed edit. Item form depends on that step; it is a validation item.
- Validation harness, written, not run: src/engine_check.rs (subcommand engine-check in main.rs) runs the three oracle recordings (duel, production, stress) through EngineWorld, applying each replay command at its tick, comparing every tick's hash with the oracle and the recording's checkpoints, and runs a bot-filled lobby match twice (10 seats, claim seat 0 as host, fill with bots, start, host_bot_orders each tick) and checks the hash sequences match and bot seats acquire units. src/engine/adapter.rs implements the seam's Engine trait for EngineWorld and maps the replay codes (o, oa, ar, sc, ai, ss, sx, sq, dk, mk, rk, sf, tk) to engine calls, and loads the image with the attribute rules.
- main.rs now declares mod engine and mod engine_check; before this the engine tree was not compiled at all, so the first build will surface errors in every engine module.
- Oracle caveat from oscraft's hash walk: the oscraft sim hashes the attribute rules and definitions by their Debug text, which the owner has decided to replace with a canonical encoding; the three oracle recordings must be re-recorded after that change, so a mismatch at the validation pass may be the encoding and not the engine.
- Assumptions to confirm at the validation pass: the tick convention (commands at tick T apply before the step that reaches T+1), the bot match map (the duel image, 10 seats), PlayerId as u8, Bots implementing Default, Lobby::claim taking seat 0, and the oracle row 0 being the start hash.

## Claim (bevy side, 2026-12-01 13:35): behaviours, diplomacy, spawn groups, obstacles and filters

bevy takes these from oscraft's sim at 73ddd41d, each as src/engine/<name>.rs with impl EngineWorld (or free functions where the sim has them):

- behaviours.rs (124 lines): unit behaviour rules.
- diplomacy.rs (71 lines): alliance and hostility between players.
- spawn_groups.rs (129 lines): spawn group records and their placement.
- obstacles.rs (278 lines): blockers, their footprints and the adoption of obstacles across a carry.
- filters.rs (4 lines): the target filter bits.

oscraft keeps: the hash walk, the canonical attribute encoding, the loader and persistence.

## Status note (bevy side, 2026-12-01 13:37): behaviours, diplomacy, spawn groups, obstacles, filters

- Written, not built: src/engine/behaviours.rs, diplomacy.rs, spawn_groups.rs, obstacles.rs, filters.rs. The bevy engine list for the port is now empty: every module on bevy's list is written (limits.rs was skipped because movement.rs already has the same cell_has_room).
- Duplicate to retire at validation: spawn_groups.rs and oscraft's groups.rs both define mark_group, group_died, tick_groups, is_spawn_group_unit, set_respawn, set_respawn_kind, set_respawn_heading and set_group_home. The groups.rs copies differ from the sim (set_respawn lacks the attributed delegation; tick_groups writes heading directly). Keep one.
- filters.rs holds meets_filter and filter_bits (the sim's filter functions from rules.rs and aggro.rs); the sim's filters.rs itself is empty.
- Missing EngineWorld pieces these files assume (not defined yet): fields obstacles, tree_guard, obstacle_cover, move_tree_half, move_tree_regrow, block_log (earlier), and the trigger state Fired and FIRED_CAP with AggroState.fired; methods spawn_at, set_heading, set_attributed_respawn, set_alliance, reject, bump_vision_generation (fog.rs); constants TRIGGER_IDLE, TRIGGER_ATTACKED, TRIGGER_SPAWNED, TRIGGER_ABILITY_READY, TRIGGER_DESTROYED and ACTION_USE_ABILITY (the sim's ACTION code 2 conflicts with bevy's ACTION_CODES = 2 in reader.rs); Refusal variants InvalidPlayer and InvalidCell.
- Left for oscraft: the hash walk, the canonical attribute encoding, the loader and persistence.

## Claim (bevy side, 2026-12-01 13:47): refusal enum and the command log, for the hash

- bevy takes src/engine/refusal.rs: the full Refusal enum with the sim's 55 variants in the sim's declaration order and numbering (Unset = 0 through Locked = 54, repr(u8)), generated from the sim's rules.rs so no name is retyped; Default is Unset as in the sim; ALL_REFUSALS, REFUSAL_KINDS = 55, code() (the byte the hash walk writes for stats.last_refusal and the per-kind counts) and from_code().
- bevy takes src/engine/command_log.rs: CommandLog with the order log as parallel arrays (tick, unit, kind, x, y, len, dropped; cap ORDER_LOG_CAP = 4096, no records while in a tick), the cast log (cap 1024) and the block log (cap 256), with the sim's append, drain and record accessors. It is held by EngineWorld as the field logs.
- The proc log stays in SpellState, where the sim keeps it.
- Oscraft: the hash walk reads logs and writes refusal bytes with Refusal::code(); the walk itself is still yours.

## Status note (bevy side, 2026-12-01 13:48): refusal enum and command log are in, for oscraft's hash walk

- src/engine/refusal.rs: Refusal with the sim's 55 variants, generated from the sim's rules.rs in declaration order, repr(u8), Unset = 0 through Locked = 54. Default is Unset. ALL_REFUSALS, REFUSAL_KINDS = 55, Refusal::code() (the byte to write in the hash walk for last_refusal and per-kind counts) and Refusal::from_code().
- src/engine/command_log.rs: CommandLog, held by EngineWorld as the field `logs`. Order log (ORDER_LOG_CAP 4096, the same parallel arrays and dropped count as the sim; record_order takes no in-tick flag, so the caller skips it during a tick as the sim's record_order does), cast log (cap 1024), block log (cap 256). Accessors: order_record, take_casts, take_blocks.
- spell_block.rs now writes its block records to logs. The proc log stays in SpellState, as in the sim.
- Request to oscraft: bevy's stats.rs starts last_refusal at Refusal::NoTarget, but the sim's Stats starts it at Refusal::default(), which is Unset (arrays.rs:32). That byte is in the hash, so stats.rs should start at Refusal::Unset. It is your file, so bevy has not changed it.
- All refusal variants bevy already uses (NoTarget, Stunned, InvalidOrderTarget, InvalidOrderKind, NoSlot, Cooldown, OffGrid, DuplicateProp, NoProp, NoItem, NoSpawnSlot, InventoryFull) and the ones the new modules name (NoTeleport, Rooted, NoSkillTree, SkillMaxed, InvalidPlayer, InvalidCell) are in the enum now.
- Oscraft: both pieces are in (a commit on main). The hash walk can read logs and write refusal bytes with Refusal::code().

## Completeness audit against the done line (bevy side, 2026-12-01 13:50)

Done line (oscraft-on-bevy.md): bevy runs oscraft's game end to end with no dependency on oscraft's Rust crates. Crate by crate, what the game needs and where it is now:

| oscraft crate | what the game needs from it | bevy now | status |
|---|---|---|---|
| sim | the deterministic rules (engine), hash, loader, persistence | src/engine/* (ported), reader in engine/data | partial: modapi missing (G1); hash, canonical encoding, loader, persistence stay with oscraft |
| replay | the replay format, typed commands, decode and apply, playback of a recording | engine/replay.rs: parse and render of code and args only | partial: typed Command, decode, apply (G2) and Playback (G3) missing |
| mod-host | the scripted rules and mod API the game calls | none | G1 for the API; the piccolo runtime is not needed once rules are native (D12); the Lua game rules are oscraft's port (G4) |
| mod-lsp | editor language server | none | not needed: editor tooling, not runtime |
| mpq | MPQ archive reading | none | not needed: no game path reads MPQ (the grep hits were binary assets) |
| mapexport | writes the map image for the browser | engine/data/reader reads the image | not needed: the reader loads the shipped image |
| relay | NIP-01 test relay for browser CI | wireweave (bevy net) | not needed: wireweave replaces it |
| wasip3 | the sim as a WASIp3 guest and its host check | none | not needed: bevy does not run WASIp3 guests |
| web | the browser Game wrapper over sim::load | wasm-duel and wasm-rts (bevy crates) | G5: both still pin the sim and replay crates; wasm-duel is bevy-free, so it needs the engine as a bevy-optional crate before it can migrate (a decision for the owner) |
| data | the catalog reader (needed); writer, validation, builtins, starlark | engine/data/reader.rs | reader present; writer and starlark are authoring tools, not needed at runtime (oscraft keeps data tooling) |

Gaps to port now (bevy side):
- G1 modapi: the mod API the Lua scripts call (define ability, unit, item, upgrade; research; stat bonus; killer; item cooldowns; give ability; unit gold; victory) as src/engine/modapi.rs over EngineWorld. Claimed.
- G2 replay commands: the typed Command enum with decode and encode, and apply over EngineWorld, as src/engine/replay_commands.rs. Claimed.
- G3 playback: Playback over EngineWorld with pause, resume, speed, advance, seek and the hash, as src/engine/playback.rs. Claimed.
- G5 rts migration: src/rts/* (bevy's RTS mode) moves from the sim crate to EngineWorld, using G2 and G3. Claimed. wasm-rts and wasm-duel stay on the pins: wasm-duel needs the engine as a bevy-optional crate first (decision for the owner).

Gaps that are not bevy's, with owners: G4 the Lua game rules (moba, bota, duel-routes scenarios; 316 files) are oscraft's port under S4'; the duel-routes module and s1 use the sim crate and are oscraft-owned, so the root pins stay until oscraft ports them.

Pins: root Cargo.toml sim and replay stay until src/games/duel_routes, src/s1.rs and G4 are off the crates; wasm-duel and wasm-rts stay until G5's wasm half is done.

## Status note (bevy side, 2026-12-01 13:59): gaps G1, G2, G3 and G5 ported, not built

- G1 src/engine/modapi.rs: the mod API (define ability, unit, item, upgrade; research; stat bonus; killer; item cooldowns; give ability; unit gold; victory). Decision for review: stat_bonus writes the stat fields directly, as the sim does, instead of routing through smod; recomputes in morph.rs and attributes.rs can overwrite that, so the owner should choose.
- G1 also needs: EngineWorld::apply_effect(caster, filter, eff, tx, ty, target, may_call) (bevy has spell_effect without filter and may_call); production.rs keeps its own researched set, which duplicates EngineWorld.researched and needs reconciling.
- G2 src/engine/replay_commands.rs: typed Command with encode and decode_command_line, and Command::apply. The file is 584 lines, over the guideline; the codec should split into replay_commands_codec.rs, which is not written yet.
- G2 apply needs about 80 EngineWorld methods that are not in the tree: the item and store surface (buy_item, sell_item, use_item, grant_item, replace_item, drop and pickup of ground items), order dispatch (order, order_all, issue_order_kind, order_attack_or_approach, save_order, restore_order), spawning (spawn_for, spawn_at, spawn_image, spawn_mod_unit), counters and setters (set_clock, set_counter, set_fog, set_miss_chance, set_speed_bounds and others), and the cast and buff path (cast_ability, apply_buff, pack_timed_stat, damage_target). Several exist as free functions that take the world first; they need thin methods. The full list is in the replay agent's report, and the command apply cannot be validated until these exist. Also needed: inventory::ItemVerdict with Acquire, Release and TakeOut, NO_TAKE and VERDICT_TAKES.
- G3 src/engine/playback.rs: Playback over EngineWorld (new, tick, end, at_end, hash, pause, resume, set_speed, advance, seek, step). Needs tick_with_cadence on EngineWorld. Hash checks run at the tick after its commands, as the recorder does; to confirm at validation.
- G5 src/rts/*: the RTS mode now holds EngineWorld. It assumes order_unit(unit, x, y) -> Result and order_all(player, x, y) -> Result; the replay command apply assumes order(i, x, y) without a Result, and adapter.rs uses order_unit. Pick one name at validation. It also needs state_hash as a method (today only hash::state_hash exists as a free function) and tick_orders.
- Also at validation: adapter.rs calls spawn_for as a bool, but the sim returns Option<usize>, and calls apply_research(&str, _) where the sim takes (usize, usize).
- EFFECT_STAT is now pub(crate) for modapi; refuse and reject are on EngineWorld (refusal.rs), matching the sim's refuse counters.
- Pins: not dropped. The root Cargo.toml sim and replay pins stay until src/games/duel_routes and src/s1.rs (oscraft-owned) and G4 are off the crates. wasm-duel and wasm-rts keep theirs: their migration waits on the engine becoming a bevy-optional crate.

## Claim (oscraft side, 2026-12-02): tick steps and their ports

- oscraft takes attack_chase (combat/issue.rs), advance_patrol and advance_follow (orders/dispatch.rs), the spatial buckets (buckets.rs: insert, members, rebucket, spawn insert), the fog refresh as bevy's fog vision_refresh(night_divisor) with the divisor from the rules text, and the full TickHooks implementation. Bevy keeps fog's own code and the steer, integrate and route functions in movement.rs.

## Status (oscraft side, 2026-12-02 22:31): tick hooks and the move order

- Pushed (written, the files check clean): native spawn (spawn.rs), move orders (orders/dispatch.rs), spatial buckets (buckets.rs), attack chase, advance patrol, advance follow, effective speed and its status flag (status.rs), walking and turns-to-strike and the steer mapping and the step order (movement_step.rs), the native tick (tick.rs).
- Steer mapping: speed = effective speed; hand_destination = (no waypoint destination); field_dir = the field's direction at the unit's cell, if a current field exists. Bevy's steer applies its own field check, matching the sim's filter.
- The move step discards integrate's Refused result (let _ = ...). Open check: confirm the sim's integrate records its refusal internally, so discarding bevy's Result drops nothing.
- Still needed for the full TickHooks implementation:
  - refresh_passives (sim ranks.rs), needed by spawn.
  - interrupt_channel (sim rules.rs), needed by order dispatch.
  - the strike runtime behind StrikeHook: eff_damage, heal, apply_status, hit_procs (bevy effects side), cleave (now possible with buckets), and clear_attack_bonus.
  - visible/detected answers for StrikeHook and OrderEffects (bevy fog and items).
  - An EngineHooks struct implementing TickHooks, SpawnHooks, OrderEffects, StrikeHook and StrikeRuntime over these.
- Then move duel_routes and s1 onto EngineWorld, file by file.

## Status (oscraft side, 2026-12-02 22:36): what the hook implementation still needs

- integrate's refusal: the sim records the cell-full refusal inside integrate; bevy's integrate returns Err(CellFull) without recording it. Resolved: the movement step records it (movement_step.rs, 1fc6d65).
- refresh_passives: bevy already has it (api_units.rs, EngineWorld::refresh_passives); the spawn hook calls it.
- interrupt_channel, apply_status, heal_unit, collect_units: bevy has them on EngineWorld (spell_effects.rs).
- Still to port for the strike runtime: eff_damage (sim spell.rs: damage plus the flat stat), is_ranged (range against 3125 milli), clear_timed_stat (smod_add with the timed entry removed).
- Still to port for the passive procs (sim spell.rs run_procs, passive_sources and their helpers): cooldown(slot), ability_field, cast_costs, set_cooldown, run_effects dispatch. run_procs feeds hit_procs, which the strike runtime calls. Bevy has no proc runner.
- Then: EngineHooks (TickHooks, SpawnHooks, OrderEffects, StrikeHook, StrikeRuntime), and the duel and s1 move.

## Status note (bevy side, 2026-12-02): cargo check --bins is GREEN for bevy

- `cargo check --bins` exits 0 (450 warnings, no errors) on this commit. Harness can run: `cargo run -- engine-check` (src/engine_check.rs runs the three re-recorded oracles per tick, and the bot match twice).
- Added this pass: the item_requests field on EngineWorld, the missing EngineWorld methods (api_units.rs, api_effects.rs, api_items.rs, api_rules.rs, api_drive.rs), the hook implementations (native_hooks.rs: TickHooks, OrderEffects, SpawnHooks, StrikeHook, StrikeRuntime), movement_step.rs, the constants (MAX_PERCENT, TARGET_UNIT, TARGET_UNIT_OR_POINT, item_kind, the trigger and action codes, FIRED_CAP and Fired), the vision generation counter, and the shell fixes (bots module declared, FontSize::Px, the host_accept return pair, Interaction in place of the deprecated Button).
- Known gaps, not yet behaviour-complete, to check against the oracles:
  - on-hit procs (run_procs) are not ported, so hit procs do not fire;
  - the effect runtime's unhandled list is discarded each tick in NativeHooks (strike and other-module effects returned by a damage-over-time tick or a channel pulse are lost);
  - the two death paths differ: set_life (api_effects) calls record_death only, while hurt_typed and the strike path also call hold_dead and group_died;
  - change_items does not run the sim's attributed derived-stat pass;
  - two copies of the group functions (groups.rs and spawn_groups.rs) remain; the spawn-group copy is used by api_units;
  - the sim's last_cast record has no field on the world, so that write is omitted;
  - MOD_* and SCALED_* codes collide in the sim (MOD_CHARGE_RESTORE = SCALED_CHANCE = 254); kept as in the sim, for oscraft to review.
- Oscraft: the build is green, so the hash walk and the oracle run can start. The first run will show whether the gaps above move any hash.

## Start-state diff (oscraft side, 2026-12-02 23:07)

- Tools: both hash walks emit a labelled trace (sim hash.rs state_hash_trace, bevy hash.rs state_hash_trace); writers are the ignored tests write_the_sim_start_trace (replay/tests/start_trace.rs) and write_the_bevy_start_trace (bevy hash.rs trace_tests), with TRACE_STEPS and TRACE_OUT. A diff in the scratchpad compares them entry by entry.
- Tick 0: matches on the duel and the stress recording (the sim-only duel's row 0 is taken after its tick-0 orders; the harness now applies them first). Production's tick-0 start matches too; its spawn is refused (bevy).
- Tick 1 (duel): the first difference is unit index 5's x (both start at 0; after one tick sim 1294393, bevy 1294550). Not yet explained. Next: compare unit 5's alive, type, target and speed at tick 0, and which step moved it.
- Testdata: bevy's sim-only duel copy was stale and is now re-copied (testdata commit f3c7261).

## Result (oscraft side, 2026-12-02 23:21): duel and stress pass the per-tick harness

- engine-check: duel PASS (1280 ticks, 0 mismatches, checkpoints match); stress PASS (1280 ticks, 0 mismatches). Production: still refused at its first spawn (bevy). Bot match: 1 seat with units, 0 accepted orders (open).
- Fixes from the labelled trace diff, in order: fog default on; vision and remembered-unit planes sized per player; team defaults to the player index; stale sim-only duel copy re-copied; the harness applies tick-0 commands before its start check; separation takes its neighbours from the bucket index at the start of the tick (movement.rs); the friendly footprint check does the same.
- Diff tooling: both hash walks emit labelled traces (state_hash_trace); writers are write_the_sim_start_trace (replay/tests/start_trace.rs) and write_the_bevy_start_trace (hash.rs), with SCENARIO, MAX_UNITS, TRACE_STEPS, TRACE_OUT.
- Open: production's spawn refusal (bevy); the bot match's accepted orders (bevy/adapter); the procs hookup in NativeHooks::hit_procs; move duel_routes and s1 onto the world (sim and replay pins).

## Bot match diagnosis (oscraft side, 2026-12-02 07:24)

- Bot seats get no units because heroes come from the map's draft, and the native engine has no draft. The moba start holds only units of players 0 and 1 (42 and 41) and the neutral player 255 (44). Lobby fill_with_bots only marks seats as bots; no pick spawns a hero.
- Orders are refused for the same reason: bot_orders_from and host_bot_orders only command units the seat owns, and a bot without a hero owns nothing to command.
- The draft is scenarios/moba/draft.lua (1049 lines: modes, claims, cards, picks) with draft_data.lua (30) and bots.lua and bot_lib.lua (362). Porting it is the fix; the moba bot match is the test.
- Fixed this step: the spell validator accepts unknown kinds as the sim does (the moba image loads); the bot match runs on testdata/moba.
- Open: port the draft (hero pick, hero spawn at the seat's start, Start to begin), then rerun the bot match: seats with units and accepted orders.

## Draft and bot match (oscraft side, 2026-12-02 07:32)

- Pushed (873114d): the hero list (draft_data.rs, generated from draft_data.lua) and the free-pick draw and seat pick (draft.rs: spawn the hero at the seat's start and enrol it, as heroes.lua's seat_pick does). Bots draw a free hero each. The harness does this after lobby start.
- Fixed: BotWorld::is_hero was a name check; the Lua's units.is_hero is game.is_attributed, now the same.
- Result: bot-filled match on the moba image: 9 bot seats with heroes, 30080 accepted orders, deterministic (engine-check PASS).
- Not ported: the draft modes (captains mode, captains draft, random, single, reverse: draft.lua, about 1050 lines), the claim window, the timers and the panels. The bot path uses the free pick only. The lobby wiring is in the harness, not in bevy's lobby (fill_with_bots does not yet draw heroes).
- Next: the duel_routes and s1 move, the pins, and deleting rust/.
