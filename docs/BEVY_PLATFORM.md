# Bevy platform features: witness rows

Source: specs/bevy-platform-features.md (owner). Numbers from the reference are not requirements; the feature set is. Each row names the engine code and the witness test. "open" rows have no code yet; the reason is given.

Witness: the platform tests (cargo test --lib platform, plus worldfolder), the moba and bota replays. Each row's test name is the witness.

## Stage 1: world model

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| World folder loads (things and their properties) | src/worldfolder.rs parse_things | implemented | a_world_folder_loads_its_things_with_their_properties |
| Save edits one block, other lines byte-identical | src/worldfolder.rs save_thing | implemented | a_save_edits_one_block_and_leaves_every_other_line_as_it_was |
| Second player sees shared state | src/worldfolder.rs Room::save | implemented | a_second_player_sees_the_shared_state_a_first_player_saved |
| Live save without restart; moved and refused errors | src/worldfolder.rs Room::save | implemented | a_live_save_does_not_restart_the_room_and_a_moved_or_unknown_block_is_refused |
| Rooms: join, solo, reset, maxPlayers | src/worldfolder.rs Room | implemented | a_room_limits_its_players_and_solo_is_one_player |
| world.yml tool list | — | open | no step loop yet to run tools in list order |
| Schema types | — | open | needs a schema format the owner has not specified |
| Starts | — | open | depends on schema types |
| Step loop (tools in list order) | — | open | needs the tool runner; not started |
| Places (space and at) | — | open | depends on the step loop |
| Built-in properties as typed fields | — | open | stored as text today; typing needs the schema |
| Per-player and private blocks | — | open | rooms store one shared text; per-player storage not started |
| Build room | — | open | needs the editor surface (stage 4) and room templates |

## Stage 2: input and screen

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Keys, pads (Pad, Pad2-Pad4), mouse and touch drive the same fields | src/platform/input.rs Input::apply | implemented | a_key_and_a_pad_button_drive_the_same_thing_field |
| Pad stick and touch stick set the stick field | src/platform/input.rs Input::apply | implemented | a_pad_stick_and_a_touch_stick_set_the_stick_field |
| Mouse and headset aim follow the settings (sensitivity, invertY) | src/platform/input.rs Input::apply | implemented | mouse_and_headset_aim_follow_the_settings |
| Settings range-checked; reduceMotion, reduceFlashing; haptics recorded | src/platform/input.rs Settings::set, Input::haptic | implemented | settings_are_range_checked_and_haptics_are_recorded |
| Pointer lock | — | open | browser API; needs the web build and a witness in the browser |
| Phone stick ring and button layout | — | open | visual layout; needs the web build |
| Goggles mark | — | open | depends on the headset hardware; not available here |
| Haptics on a device | — | open | the model records requests; delivery needs a device |

## Stage 3: boxes and UI

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Classes and hover state | src/platform/boxes.rs Boxed | implemented | a_styled_box_has_its_classes_and_a_hover_state |
| Scroll clamped to content | src/platform/boxes.rs Boxed::scroll_by | implemented | a_scrolling_box_clamps_its_offset_to_its_content |
| Text input needs focus and respects its limit | src/platform/boxes.rs Boxed::type_text | implemented | text_input_needs_focus_and_respects_its_limit |
| Long lists counted; safe-area insets | src/platform/boxes.rs Boxed::count, safe_area | implemented | a_long_list_counts_every_box_and_safe_area_respects_insets |
| CSS styling, text layout, rendering | — | open | needs a renderer; the model holds classes, not styles |
| Backdrop blur, cursor, press boxes, first-act prompt, HUD | — | open | rendering-only; needs the web build |
| World boxes on planes | — | open | needs the 3D scene |

## Stage 4: god mode (live editor)

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Edit a property; only that block changes | src/platform/editor.rs Editor::set_prop | implemented | a_god_mode_edit_changes_one_block_and_leaves_the_rest_untouched |
| Undo restores exact text; redo reapplies | src/platform/editor.rs Editor::undo, redo | implemented | undo_restores_the_exact_text_and_redo_reapplies_it |
| Refused edit leaves the text alone | src/platform/editor.rs Editor::set_prop | implemented | an_edit_to_an_unknown_thing_is_refused_and_leaves_the_text_alone |
| A new edit clears redo | src/platform/editor.rs Editor | implemented | a_new_edit_clears_the_redo_history |
| Eye (fly and walk), hand (take, move, turn, size, copy, paste, clone, cut, remove), brush, sliders, tool list, held thing, grips | — | open | needs the 3D scene and pointer input; the save path exists |

## Stage 5: drawing

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Mesh and model exports, chunk terrain, shaders, textures, buffers, instances, passes, lods, asset store | — | open | GPU rendering in the web build; the repo's render code exists but not wired to world files; needs a GPU witness |

## Stage 6: physics, matter and worn items

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Ray passes passable things, stops at solid ones | src/platform/matter.rs first_solid_hit | implemented | a_ray_passes_a_passable_thing_and_stops_at_a_solid_one |
| Worn item follows a moving body | src/platform/matter.rs position_of | implemented | a_worn_item_follows_its_moving_carrier |
| Matter rings only when hard enough at speed | src/platform/matter.rs rings_on_hit | implemented | matter_rings_only_when_hard_enough_at_speed |
| Density, hardness, sound keeps | src/platform/matter.rs Matter | implemented (data) | the fields are read by rings_on_hit; sound keeping is stored only |
| Holds and hangs on body parts | — | open | the model has carriers, not named joints |
| Wind and fog flow | — | open | no fluid model yet |

## Stage 7: social, economy and publishing

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Buy with credits; once items; owns | src/platform/economy.rs Store::buy | implemented | a_buy_takes_credits_and_shows_in_owns |
| Once item refused twice; poor buyer refused; unknown item | src/platform/economy.rs Store::buy | implemented | a_once_item_cannot_be_bought_twice_and_a_poor_buyer_is_refused |
| Score lands on a board, once per player, in its direction | src/platform/economy.rs Board | implemented | a_score_lands_on_the_board_once_per_player_in_its_direction |
| Publish needs cover and age rating; status changes; unpublish | src/platform/economy.rs Listing | implemented | publish_needs_a_cover_and_an_age_rating_and_changes_status |
| Likes once per person | src/platform/economy.rs Listing::like | implemented | publish_needs_a_cover_and_an_age_rating_and_changes_status |
| Accounts, guests, friends, party, guild, invites, online | — | open | Account holds name, guest, friends; the server (online, invites, guilds) is not built |
| Chat channels, notifications, moments | — | open | needs the server |
| Achievements, trophies, leaderboards by job | — | open | Board exists; score jobs and trophy files need the world loader's step loop (stage 1) |
| Reviews, mods catalog, rename, archive, versions, design and history files | — | open | needs the server and file history |

## Stage 8: engines and platform rules

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Engine core read from config; core 2 and 6 load on the legacy reader; unknown cores refused | src/platform/engine_rules.rs core_of, load_core | implemented | a_world_with_engine_core_two_loads_on_the_legacy_reader |
| Code only from own files | src/platform/engine_rules.rs own_script_only | implemented | code_comes_only_from_the_worlds_own_files |
| Loading without a splash | — | open | depends on the web build's loader |
| Picture detail setting | — | open | depends on stage 5 |

## Summary

Implemented rows: stage 1 5, stage 2 4, stage 3 4, stage 4 4, stage 6 3 plus data, stage 7 5, stage 8 2. Open rows are listed above with their reasons; stage 5 is open as a whole because it needs a GPU witness.
