# Rules handed over by oscraft

oscraft removed its Lua rules and its old client on 2026-12-22; bevy is the one game. The Lua stays readable at oscraft commit `d8e0e3a09c54f413cf8bfe56c44aee17b053e3cb`, and `AGENTS.md` at that commit records the 6.88g source of each rule:

    git -C /data/workspace/oscraft show d8e0e3a09c54f413cf8bfe56c44aee17b053e3cb:scenarios/moba/courier.lua

A replay that hash-matches proves only the rules that fire inside it, so a match says nothing about a module listed as open here.

## Open: no counterpart in bevy

oscraft matched these by file name and public function, not line by line. Check a module against `src/games/moba` and `crates/engine` before porting it, and move its line to "Covered" with the file that holds the rule.

- ability_fx.lua (1031 lines)
- ability_keys.lua (127 lines)
- ability_text_688g.lua (450 lines)
- aegis.lua (103 lines)
- announce.lua (381 lines)
- announce_sounds.lua (80 lines)
- area_spells.lua (342 lines)
- attack_spells.lua (441 lines)
- bottle.lua (364 lines)
- buff_fx.lua (138 lines)
- chat_cmds.lua (431 lines)
- chat_core.lua (201 lines)
- chat_lobby.lua (381 lines)
- chat_text.lua (141 lines)
- commands.lua (67 lines)
- commend.lua (44 lines)
- controls.lua (871 lines)
- core/bounty.lua (121 lines)
- core/counter.lua (22 lines)
- core/reduction.lua (79 lines)
- core/respawn.lua (24 lines)
- courier.lua (470 lines)
- courier_homes_688g.lua (13 lines)
- courier_kinds.lua (39 lines)
- deny_mark.lua (52 lines)
- effects.lua (257 lines)
- forms.lua (84 lines)
- glyph.lua (52 lines)
- hero_acronyms.lua (130 lines)
- hero_scale_688g.lua (57 lines)
- hero_sides.lua (3 lines)
- hero_spells.lua (340 lines)
- hotkeys.lua (20 lines)
- init.lua (63 lines)
- kill_gold.lua (296 lines)
- leave.lua (98 lines)
- levelup.lua (22 lines)
- match_stats.lua (287 lines)
- melee_reach.lua (4 lines)
- mines.lua (247 lines)
- mode_rules.lua (60 lines)
- night_stalker.lua (81 lines)
- observer.lua (110 lines)
- panels.lua (2409 lines)
- patrol.lua (11 lines)
- pings.lua (72 lines)
- post_view.lua (322 lines)
- projectiles.lua (251 lines)
- questlog.lua (29 lines)
- recap.lua (161 lines)
- respawn_terms.lua (119 lines)
- runes.lua (162 lines)
- scoreboard.lua (156 lines)
- seat_colours.lua (30 lines)
- shared/config.lua (12 lines)
- shared/units.lua (32 lines)
- skills.lua (18 lines)
- speed_lock.lua (19 lines)
- spell_kit.lua (168 lines)
- spells.lua (370 lines)
- stack_spells.lua (158 lines)
- super_creeps.lua (46 lines)
- talents.lua (52 lines)
- taunt.lua (14 lines)
- toggle_spells.lua (271 lines)
- tome.lua (28 lines)
- treant.lua (27 lines)
- trees.lua (279 lines)
- trees_688g.lua (3478 lines)
- trigger_earthshaker.lua (42 lines)
- trigger_huskar.lua (175 lines)
- trigger_jakiro.lua (171 lines)
- trigger_lib.lua (128 lines)
- trigger_lycan.lua (76 lines)
- trigger_spells.lua (1211 lines)
- trigger_spells_a_b.lua (1459 lines)
- trigger_spells_c_d.lua (917 lines)
- trigger_spells_hero.lua (587 lines)
- ui_fill.lua (156 lines)
- upgrades.lua (77 lines)
- win.lua (36 lines)

## Open in part

- draft.lua: draft_*.rs hold the mode models; the claim phase, bank timers and lobby wiring are not ported (docs/MOBA_DRAFT_MODES.md)
- heroes.lua: xp share and attribute bonuses are in xp_share.rs and hero_stats.rs; respawn, buyback, assists and seat rules are not
- modes.lua: only the mode models in draft_*.rs

## Covered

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
- stats.lua: hero_stats.rs
- draft_data.lua: crates/engine/src/draft_data.rs
- bot_lib.lua: crates/engine/src/bots.rs
- bots.lua: crates/engine/src/bots.rs
- duel and production modules (clock, economy_start, harvest, production, transport, unit_rules): src/games/duel_routes

## Bota pack

Same modules as moba, except (number of differing lines):

- differs ability_text_688g.lua 8
- only-bota bota_roster.lua
- differs chat_cmds.lua 2
- differs controls.lua 45
- differs draft_data.lua 49
- differs forms.lua 4
- differs hero_acronyms.lua 151
- differs hero_scale_688g.lua 108
- differs item_forms.lua 2
- differs mines.lua 4
- differs panels.lua 386
- differs toggle_spells.lua 2
- differs trigger_lycan.lua 2
- differs trigger_spells.lua 36
- differs trigger_spells_a_b.lua 40
- differs trigger_spells_hero.lua 2
- differs turn_rates.lua 250
- differs ui_fill.lua 280

## Pack data

oscraft's `scenarios/moba/units_heroes.osd` has five newer `backswing_ms=53` values, all marked GUESS. The packed image and the recording match the copy in `data/osd/moba`, so bevy keeps its copy.
