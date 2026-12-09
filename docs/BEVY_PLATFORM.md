# Bevy platform features: witness rows

Source: specs/bevy-platform-features.md (owner). Numbers from the reference are not requirements; the feature set is. Each row names the engine code and the witness test. "open" rows have no code yet; the reason is given.

Witnesses: cargo test --lib platform (Rust models), cargo test --lib worldfolder, node scripts/check-platform-server.cjs (the local platform server over HTTP), node scripts/check-platform-dom.cjs (headless chromium loads web/platform/index.html), and the moba and bota replays.

Scope notes:
- The DOM renderer (web/platform/boxes.js) draws boxes as HTML. It is not the Bevy scene; the 3D world boxes are CSS planes.
- The platform server (scripts/platform-server.cjs) is in memory. A restart clears its state.
- Browser witnesses run through the chromium at /data/cache/bin/chromium; the gate host has it.

## Stage 1: world model

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| World folder loads (things and their properties) | src/worldfolder.rs parse_things | implemented | a_world_folder_loads_its_things_with_their_properties |
| Save edits one block, other lines byte-identical | src/worldfolder.rs save_thing | implemented | a_save_edits_one_block_and_leaves_every_other_line_as_it_was |
| Second player sees shared state | src/worldfolder.rs Room::save | implemented | a_second_player_sees_the_shared_state_a_first_player_saved |
| Live save without restart; moved and refused errors | src/worldfolder.rs Room::save | implemented | a_live_save_does_not_restart_the_room_and_a_moved_or_unknown_block_is_refused |
| Rooms: join, solo, reset, maxPlayers | src/worldfolder.rs Room | implemented | a_room_limits_its_players_and_solo_is_one_player |
| world.yml tool list | — | open | the step loop that runs the list is not built |
| Schema types | — | open | the owner has not specified the schema format |
| Starts | — | open | depends on schema types |
| Step loop (tools in list order) | — | open | the tool runner is not built |
| Places (space and at) | — | open | depends on the step loop |
| Built-in properties as typed fields | — | open | properties are stored as text; typing needs the schema |
| Per-player and private blocks | — | open | rooms hold one shared text; per-player storage is not built |
| Build room | — | open | needs room templates and the stage 4 surface, not yet joined |

## Stage 2: input and screen

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Keys, pads (Pad, Pad2-Pad4), mouse and touch drive the same fields | src/platform/input.rs Input::apply | implemented | a_key_and_a_pad_button_drive_the_same_thing_field |
| Pad stick and touch stick set the stick field | src/platform/input.rs Input::apply | implemented | a_pad_stick_and_a_touch_stick_set_the_stick_field |
| Mouse and headset aim follow the settings (sensitivity, invertY) | src/platform/input.rs Input::apply | implemented | mouse_and_headset_aim_follow_the_settings |
| Settings range-checked; reduceMotion, reduceFlashing; haptics recorded | src/platform/input.rs Settings::set, Input::haptic | implemented | settings_are_range_checked_and_haptics_are_recorded |
| Pointer lock | — | open | needs a pointer-lock witness in the browser; not written yet |
| Phone stick ring and button layout | — | open | needs the touch layout in the DOM renderer; not written yet |
| Goggles mark | — | open | needs headset hardware to witness |
| Haptics on a device | — | open | the model records requests; delivery needs a device |

## Stage 3: boxes and UI

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Classes and hover state | src/platform/boxes.rs Boxed; web/platform/boxes.js render | implemented | a_styled_box_has_its_classes_and_a_hover_state; check-platform-dom: a styled box renders, hover state |
| Style (CSS), text, children | web/platform/boxes.js render | implemented | check-platform-dom: a styled box renders with its classes |
| Scroll clamped to content | src/platform/boxes.rs scroll_by; boxes.js inner flow-root | implemented | a_scrolling_box_clamps_its_offset_to_its_content; check-platform-dom: a long list scrolls and stops at its content end |
| Long lists counted | src/platform/boxes.rs count | implemented | a_long_list_counts_every_box_and_safe_area_respects_insets |
| Text input needs focus and respects its limit | src/platform/boxes.rs type_text; boxes.js text-input | implemented | text_input_needs_focus_and_respects_its_limit; check-platform-dom: text input takes text up to its limit |
| Safe-area insets | src/platform/boxes.rs safe_area | implemented (model) | a_long_list_counts_every_box_and_safe_area_respects_insets; the DOM does not apply it yet |
| Backdrop blur | boxes.js style backdropFilter | implemented | check-platform-dom: backdrop blur is applied by style |
| Cursor | boxes.js style cursor | implemented | check-platform-dom: the cursor style is applied |
| Press boxes | boxes.js pointerdown/pointerup | implemented | check-platform-dom: a press box shows its pressed state; the pressed state clears on release |
| First-act prompt | boxes.js mount firstAct | implemented | check-platform-dom: the first action dismisses the prompt |
| HUD | boxes.js style position fixed | implemented | check-platform-dom: the HUD is fixed to the viewport |
| Screen boxes | boxes.js (fixed and flow boxes) | implemented | check-platform-dom: a styled box renders |
| World boxes on planes | boxes.js style transform | implemented (CSS plane, not the 3D scene) | check-platform-dom: a world box is placed on a plane with a transform |

## Stage 4: god mode (live editor)

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Edit a property; only that block changes | src/platform/editor.rs set_prop | implemented | a_god_mode_edit_changes_one_block_and_leaves_the_rest_untouched |
| Undo restores exact text; redo reapplies | src/platform/editor.rs undo, redo | implemented | undo_restores_the_exact_text_and_redo_reapplies_it |
| Refused edit leaves the text alone | src/platform/editor.rs set_prop | implemented | an_edit_to_an_unknown_thing_is_refused_and_leaves_the_text_alone |
| A new edit clears redo | src/platform/editor.rs commit | implemented | a_new_edit_clears_the_redo_history |
| Hand: take, put down, move, turn, size | src/platform/editor.rs take, put_down, move_to, turn, size | implemented | hand_tools_take_move_turn_size_and_remove_with_undo |
| Hand: copy, paste, clone, cut, remove | src/platform/editor.rs copy, paste, clone_thing, cut, remove | implemented | copy_paste_clone_and_cut_make_and_move_blocks_with_undo; hand_tools_take_move_turn_size_and_remove_with_undo |
| Eye: fly and walk | src/platform/god.rs Eye | implemented | fly_moves_in_all_three_axes_and_walk_stays_on_the_ground |
| Sliders for range fields | src/platform/god.rs Slider | implemented | a_slider_clamps_to_its_range |
| Brush for land | src/platform/terrain.rs Chunk::brush | implemented | a_brush_raises_the_centre_and_tilts_the_normals_around_it |
| Tool list (god/part.yml, god/tool) | — | open | needs the tool-list file format from stage 1 (schema) |
| Held thing: grips, handles, frame of the held thing, letters | — | open | take sets a held flag; grips, handles and letters need the 3D scene |

## Stage 5: drawing

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Chunk terrain meshes | src/platform/terrain.rs Chunk::mesh | implemented (mesh data) | a_chunk_meshes_every_cell_into_two_triangles |
| Shaders (WGSL with shared helpers) | src/platform/shaders.rs terrain_source; src/platform/shaders/*.wgsl | implemented (source); device compile open | the_terrain_shader_has_both_entry_points_and_uses_the_shared_helper |
| Shader-drawn mesh and terrain chunk on the device | — | open | needs the GPU draw path in the web build |
| Mesh and model exports, buffers, instances, passes, lods, detail | — | open | needs the GPU pipeline |
| Textures and surfaces | — | open | needs the texture pipeline |
| CDN and local asset store with naming rules | — | open | needs an asset server, not built |

## Stage 6: physics, matter and worn items

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Ray passes passable things, stops at solid ones | src/platform/matter.rs first_solid_hit | implemented | a_ray_passes_a_passable_thing_and_stops_at_a_solid_one |
| Worn item follows a moving body | src/platform/matter.rs position_of | implemented | a_worn_item_follows_its_moving_carrier |
| Matter rings only when hard enough at speed | src/platform/matter.rs rings_on_hit | implemented | matter_rings_only_when_hard_enough_at_speed |
| Density, hardness, sound keeps (data) | src/platform/matter.rs Matter | implemented (data) | read by rings_on_hit; sound keeping is stored only |
| Holds and hangs on body parts | — | open | the model has carriers, not named joints; needs the body rig |
| Wind and fog flow | — | open | needs a fluid model, not built |

## Stage 7: social, economy and publishing

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Accounts: name, guest, rename | scripts/platform-server.cjs createAccount, rename | implemented | check-platform-server: account created; guest flag kept; rename moves the account |
| Friends (invite, accept, mutual, follow rename) | platform-server.cjs friends routes | implemented | check-platform-server: friends are mutual; friends follow a rename |
| Online (presence, expiry) | platform-server.cjs presence, online | implemented | check-platform-server: a player online after presence; presence expires after a minute |
| Party (create, join, leave) | platform-server.cjs parties | implemented | check-platform-server: a party holds its members and loses one who leaves |
| Guild (create, join, name taken) | platform-server.cjs guilds | implemented | check-platform-server: a guild takes a new member; second guild refused |
| Chat channels (say, channels, unsay) | platform-server.cjs chat routes | implemented | check-platform-server: say lands in its channel; only the author can unsay |
| Notifications from server things | platform-server.cjs notifications | implemented | check-platform-server: a server notification reaches the player |
| Moments (clip and share) | platform-server.cjs moments | implemented | check-platform-server: a moment is shared |
| Achievements | platform-server.cjs achievements | implemented | check-platform-server: achievement is recorded on the account |
| Trophies (records with tier) | platform-server.cjs trophies | implemented (records; voxel trophy files open) | check-platform-server: a trophy is recorded with its tier |
| Voxel trophy files | — | open | needs the voxel model format, not built |
| Leaderboards (score submit, direction) | platform-server.cjs scores, boards | implemented | check-platform-server: score board keeps the best and sorts by direction |
| Sell and buy (credits, once, owns) | src/platform/economy.rs Store; platform-server.cjs purchases | implemented | a_buy_takes_credits_and_shows_in_owns; check-platform-server: purchase takes credits |
| Publish and unpublish with status, cover, age rating | src/platform/economy.rs Listing; platform-server.cjs worldAction | implemented | publish_needs_a_cover_and_an_age_rating_and_changes_status; check-platform-server: publish refused without a cover |
| Archive and unarchive | platform-server.cjs worldAction | implemented | check-platform-server: archive and unarchive |
| Versions | platform-server.cjs worldAction version | implemented | check-platform-server: versions are numbered |
| Room reset | src/worldfolder.rs Room::reset | implemented | a_room_limits_its_players_and_solo_is_one_player |
| Reviews and likes | platform-server.cjs review, like | implemented | check-platform-server: reviews average and likes count once per player |
| Mods catalog | platform-server.cjs mods | implemented | check-platform-server: publish changes status and lists the mod |
| design.md and history files | platform-server.cjs design, history | implemented (records; file format open) | check-platform-server: design edits keep a numbered history |
| Chat "unsaid" and waiting notes | — | open | waiting notes need a delivery queue, not built |

## Stage 8: engines and platform rules

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Engine core read from config; cores 2 and 6 load on the legacy reader; unknown cores refused | src/platform/engine_rules.rs core_of, load_core | implemented | a_world_with_engine_core_two_loads_on_the_legacy_reader |
| Code only from own files | src/platform/engine_rules.rs own_script_only | implemented | code_comes_only_from_the_worlds_own_files |
| Loading without a splash | — | open | depends on the web build's loader |
| Picture detail setting | — | open | depends on the stage 5 draw path |

## Summary

Open rows are listed above with reasons. The remaining open rows need a Bevy 3D scene, a device, a GPU, or a file format the owner has not specified.
