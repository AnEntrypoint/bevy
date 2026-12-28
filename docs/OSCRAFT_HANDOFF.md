# Rules handed over by oscraft

oscraft removed its Lua rules and its old client on 2026-12-22; bevy is the one game. The Lua stays readable at oscraft commit `d8e0e3a09c54f413cf8bfe56c44aee17b053e3cb`, and `AGENTS.md` at that commit records the 6.88g source of each rule:

    git -C /data/workspace/oscraft show d8e0e3a09c54f413cf8bfe56c44aee17b053e3cb:scenarios/moba/courier.lua

A replay that hash-matches proves only the rules that fire inside it. The other modules are covered by their unit tests, and by `src/games/moba/full_match.rs`, which plays bot matches and casts every ability on two peers.

Files without a path are in `src/games/moba`.

## Covered

- ability_fx.lua: ability_fx.rs
- ability_keys.lua: ability_keys.rs
- ability_text_688g.lua: ability_text.rs
- aegis.lua: aegis.rs
- announce.lua: announce.rs
- announce_sounds.lua: announce_sounds.rs
- area_spells.lua: area_spells.rs
- attack_spells.lua: attack_spells.rs
- bottle.lua: bottle.rs
- buff_fx.lua: buff_fx.rs
- chat_cmds.lua: chat.rs, src/shell/lobby.rs
- chat_core.lua: chat.rs, src/shell/chat_view.rs
- chat_lobby.lua: chat.rs, src/shell/lobby.rs
- chat_text.lua: chat.rs
- commands.lua: action.rs, dispatch.rs
- commend.lua: commend.rs
- controls.lua: src/shell/controls.rs
- core/bounty.lua: bounty.rs
- core/counter.lua: game.rs
- core/reduction.lua: reduction.rs
- core/respawn.lua: respawn.rs
- courier.lua: courier.rs
- courier_homes_688g.lua: courier_data.rs
- courier_kinds.lua: courier_data.rs
- deny_mark.lua: deny_mark.rs
- effects.lua: effects.rs
- forms.lua: forms.rs
- glyph.lua: glyph.rs
- hero_acronyms.lua: hero_acronyms.rs
- hero_scale_688g.lua: hero_scale.rs
- hero_sides.lua: hero_sides.rs
- hero_spells.lua: hero_spells.rs
- hotkeys.lua: src/shell/controls.rs
- init.lua: dispatch.rs, mods.rs
- kill_gold.lua: kill_gold.rs
- leave.lua: leave.rs
- levelup.lua: levelup.rs
- match_stats.lua: match_stats.rs
- melee_reach.lua: not ported; effects.rs picks melee_hit by the attacker's missile speed
- mines.lua: mines.rs
- mode_rules.lua: mode_rules.rs
- night_stalker.lua: night_stalker.rs
- observer.lua: observer.rs
- panels.lua: hud.rs, src/shell/panels.rs
- patrol.lua: patrol.rs
- pings.lua: pings.rs
- post_view.lua: post_view.rs
- projectiles.lua: projectile_spells.rs
- questlog.lua: questlog.rs
- recap.lua: recap.rs
- respawn_terms.lua: respawn_terms.rs
- runes.lua: runes.rs
- scoreboard.lua: scoreboard.rs
- seat_colours.lua: seat_colours.rs
- shared/config.lua: game.rs
- shared/units.lua: units.rs
- skills.lua: skills.rs
- speed_lock.lua: speed_lock.rs
- spell_kit.lua: spell_lib.rs
- spells.lua: spells.rs
- stack_spells.lua: stack_spells.rs
- super_creeps.lua: super_creeps.rs
- talents.lua: talents.rs
- taunt.lua: taunt.rs
- toggle_spells.lua: toggle_spells.rs
- tome.lua: tome.rs
- treant.lua: treant.rs
- trees.lua: trees.rs
- trees_688g.lua: trees_data.rs
- trigger_earthshaker.lua: trigger_earthshaker.rs
- trigger_huskar.lua: trigger_huskar.rs
- trigger_jakiro.lua: trigger_jakiro.rs
- trigger_lib.lua: spell_lib.rs
- trigger_lycan.lua: trigger_lycan.rs
- trigger_spells.lua: trigger_spells.rs
- trigger_spells_a_b.lua: trigger_spells_a_b.rs
- trigger_spells_c_d.lua: trigger_spells_c_d.rs
- trigger_spells_hero.lua: trigger_spells_hero.rs
- ui_fill.lua: ui_fill.rs
- upgrades.lua: upgrades.rs
- win.lua: win.rs
- draft.lua: draft_flow.rs, src/shell/draft.rs, src/shell/lobby.rs
- heroes.lua: heroes.rs, respawn.rs, xp_share.rs, hero_stats.rs
- modes.lua: modes.rs
- camps.lua: camps.rs
- camps_688g.lua: camp_data.rs
- clock.lua: clock.rs
- lanes.lua: waves.rs, chase.rs, march.rs
- item_forms.lua: item_forms.rs
- protection.lua: protection.rs
- targeting.lua: targeting.rs, redirect.rs
- shops.lua: shops.rs
- shops_688g.lua: shops.rs
- store.lua: store.rs
- turn_rates.lua: turn_rates.rs
- unit_rules.lua: unit_rules.rs
- shared/xp.lua: xp_share.rs
- draft_data.lua: crates/engine/src/draft_data.rs
- bot_lib.lua: crates/engine/src/bots.rs
- bots.lua: crates/engine/src/bots.rs
- duel and production modules (clock, economy_start, harvest, production, transport, unit_rules): src/games/duel_routes

## Bota pack

Same modules as moba, except (number of differing lines):

- differs ability_text_688g.lua 8: covered: `BOTA_ROWS` in ability_text.rs
- only-bota bota_roster.lua: not a rule: only the pack build read it (slot, label, model and portrait names); the labels equal the acronym table
- differs chat_cmds.lua 2: covered: chat.rs
- differs controls.lua 45: ported: one_hand.rs and `one_hand_fire` in src/shell/controls.rs. In moba a point spell with no target goes to the cursor, else a full range ahead of the hero; in bota it lands at the hero
- differs draft_data.lua 49: ported: `BOTA_ROSTER` in crates/engine/src/draft_data.rs (24 heroes, one group, sentinel_last 11, no techies), chosen by `Roster::of`; `Flow::begin_with` takes a roster. The random and card drafts deal at most the heroes the roster has. The lobby, its drafts, hero grid, rolls and random picks read `Roster` through the lobby's `Pack`, which every lobby frame names
- differs forms.lua 4: covered: `bota_base` in forms.rs
- differs hero_acronyms.lua 151: covered: `BOTA` in hero_acronyms.rs, equal row by row
- differs hero_scale_688g.lua 108: covered: hero_scale.rs, equal row by row
- differs item_forms.lua 2: covered: item_forms.rs (terrorblade is lankdad)
- differs mines.lua 4: cosmetic: a renamed constant
- differs panels.lua 386: covered: the two hero tables (`BOTA_BASE`, `BOTA_PRIMARY`) in ui_fill.rs, equal row by row; nothing else differs
- differs toggle_spells.lua 2: cosmetic: source text
- differs trigger_lycan.lua 2: covered: `HOME_BOTA` in trigger_lycan.rs
- differs trigger_spells.lua 36: covered: the hero kinds in trigger_spells.rs; the rest is variable names
- differs trigger_spells_a_b.lua 40: cosmetic: variable names and source text
- differs trigger_spells_hero.lua 2: covered: trigger_spells_hero.rs (faceless_void is finger_dan)
- differs turn_rates.lua 250: covered: turn_rates.rs, equal row by row
- differs ui_fill.lua 280: covered: ui_fill.rs, equal row by row

The bota tables are keyed `treant` and `night_stalker`, but the units are named `dino` and `grey`, so in oscraft and here those two take the fallbacks for scale (100) and turn rate (the engine's). Here `table_key` in ui_fill.rs reads their roles, attribute group and base attributes from the `treant` and `night_stalker` rows, and a bota hero is called by its own name (Neckbeard), where oscraft's lobby table called it after its source hero (Legion Commander).

## Kept or changed on purpose

- Fountain health: 50000 points wrap negative in Q16. The stored value is in the state hash from tick 0, so it stays. No unit of either recording hits a fountain (any hit, even of 0 damage, would have killed it, and both fountains are alive at the last tick), so `inflict` in crates/engine/src/combat/damage.rs reads a wrapped health unsigned, and one hit no longer kills it. protection.rs still takes all damage off fountains.
- Bots: `bot_lib.lua` named items by index with costs that do not match the catalogue, so its bots could not buy. bots.rs shops by item name at the catalogue's cost, from the seat's start position beside the shops, and crosses an item off when the hero holds it. Bots also retreat to that start; in oscraft only seats 0 and 1 had a base to retreat to. Bot decisions are not in the recordings, their orders are inputs.

## Pack data

oscraft's `scenarios/moba/units_heroes.osd` has five newer `backswing_ms=53` values, all marked GUESS. The packed image and the recording match the copy in `data/osd/moba`, so bevy keeps its copy.
