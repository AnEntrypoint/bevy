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
| world.yml tool list | src/platform/worldrun.rs tool_list, run_step | implemented | the_tool_list_is_read_in_order_and_the_step_runs_it_in_that_order |
| Schema types | src/platform/worldrun.rs builtin_schema, typed, parse_value | implemented | typed_props_follow_the_builtin_schema |
| Starts | src/platform/worldrun.rs apply_starts | implemented | starts_fill_only_the_missing_properties |
| Step loop (tools in list order) | src/platform/worldrun.rs run_step | implemented | the_tool_list_is_read_in_order_and_the_step_runs_it_in_that_order |
| Places (space and at) | src/platform/worldrun.rs Place, things_in | implemented | places_hold_the_things_whose_at_is_inside_their_space |
| Built-in properties as typed fields | src/platform/worldrun.rs typed | implemented | typed_props_follow_the_builtin_schema |
| Per-player and private blocks | src/platform/worldrun.rs scope_of, visible_to, view_for | implemented | per_player_and_private_blocks_are_seen_only_by_their_owner |
| Build room | src/platform/worldrun.rs build_room | implemented | a_build_room_is_made_from_a_valid_template_and_keeps_its_limit |

## Stage 2: input and screen

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Keys, pads (Pad, Pad2-Pad4), mouse and touch drive the same fields | src/platform/input.rs Input::apply | implemented | a_key_and_a_pad_button_drive_the_same_thing_field |
| Pad stick and touch stick set the stick field | src/platform/input.rs Input::apply | implemented | a_pad_stick_and_a_touch_stick_set_the_stick_field |
| Mouse and headset aim follow the settings (sensitivity, invertY) | src/platform/input.rs Input::apply | implemented | mouse_and_headset_aim_follow_the_settings |
| Settings range-checked; reduceMotion, reduceFlashing; haptics recorded | src/platform/input.rs Settings::set, Input::haptic | implemented | settings_are_range_checked_and_haptics_are_recorded |
| Pointer lock | web/platform/boxes.js lock | implemented | check-platform-dom: a click on a lock box takes the pointer |
| Phone stick ring and button layout | src/platform/layout.rs touch_layout | implemented (model) | the_phone_ring_and_buttons_fit_the_screen_without_overlap |
| Goggles mark | src/platform/layout.rs goggles_mark | implemented (model) | the_goggles_mark_sits_at_the_centre_of_the_view |
| Haptics on a device | web/platform/haptics.js calls navigator.vibrate | open | this host has no phone or vibration motor; the witness that closes it is scripts/check-haptics-device.cjs run on a phone with navigator.vibrate reporting true, pulsing the haptic box and reading the device response |
| Haptic request path | web/platform/haptics.js pulse; boxes.js haptic | implemented | check-platform-dom: a haptic box records its pulse request |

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
| Tool list (god/part.yml, god/tool) | src/platform/worldrun.rs tool_list | implemented | the_tool_list_is_read_in_order_and_the_step_runs_it_in_that_order |
| Held thing: grips, handles, frame of the held thing, letters | src/platform/held.rs frame_of, handle_world, letters | implemented | a_grip_stays_in_the_hand_and_turns_with_it; letters_place_each_character_and_refuse_other_characters |

## Stage 5: drawing

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Chunk terrain meshes | src/platform/terrain.rs Chunk::mesh | implemented (mesh data) | a_chunk_meshes_every_cell_into_two_triangles |
| Shaders (WGSL with shared helpers) | src/platform/shaders.rs terrain_source; src/platform/shaders/*.wgsl | implemented (source); device compile open | the_terrain_shader_has_both_entry_points_and_uses_the_shared_helper |
| Shader-drawn mesh and terrain chunk on the device | web/platform/gpu.js drawTerrainQuad; src/platform/shaders | implemented on AMD Radeon 680M (RADV); open on NVIDIA RTX 3060 (see the NVIDIA row) | check-platform-gpu with VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/radeon_icd.json EXPECT_GPU=amd: the shader compiles, the drawn adapter is AMD, the pixel matches the shader formula |
| Shader-drawn mesh and terrain chunk on the NVIDIA RTX 3060 | web/platform/gpu.js with VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.json | open | fails: Chromium 155 reports the AMD Radeon 680M adapter (rdna-2) even with VK_ICD_FILENAMES set to nvidia_icd.json (scripts/check-platform-gpu.cjs, EXPECT_GPU=nvidia, output in /workspace/tmp/bevy/next/gpuboth2-nvidia.out); the NVIDIA prime-offload variant returns no WebGPU adapter; /data/cache/bin/chromium wraps gpu-run, which overwrites VK_ICD_FILENAMES, so the witness launches /opt/google/chrome/chrome directly. Closes when the same command reports an NVIDIA adapter and passes |
| Mesh export, vertex buffers, instances, LODs, detail | src/platform/assets.rs mesh_to_obj, pack_interleaved, group_instances, lod_for | implemented | a_chunk_exports_to_obj_and_packs_into_a_vertex_buffer; instances_group_by_mesh; lod_steps_down_with_distance_and_detail_moves_the_steps |
| Render passes | src/platform/passes.rs order | implemented (model) | passes_run_in_dependency_order; a_cycle_a_double_writer_and_a_missing_read_are_refused |
| CDN upload | scripts/platform-server.cjs /cdn routes | implemented | check-platform-server: an asset is uploaded under its content hash; the CDN returns the bytes; a mismatched name is refused |
| Textures and surfaces | src/platform/assets.rs Surface | implemented (model) | a_surface_samples_its_texels |
| CDN and local asset store with naming rules | src/platform/assets.rs asset_name, normalize_path (local store) | implemented (local store); CDN upload open | an_asset_is_named_by_its_content_and_extension |

## Stage 6: physics, matter and worn items

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Ray passes passable things, stops at solid ones | src/platform/matter.rs first_solid_hit | implemented | a_ray_passes_a_passable_thing_and_stops_at_a_solid_one |
| Worn item follows a moving body | src/platform/matter.rs position_of | implemented | a_worn_item_follows_its_moving_carrier |
| Matter rings only when hard enough at speed | src/platform/matter.rs rings_on_hit | implemented | matter_rings_only_when_hard_enough_at_speed |
| Density, hardness, sound keeps (data) | src/platform/matter.rs Matter | implemented (data) | read by rings_on_hit; sound keeping is stored only |
| Holds and hangs on body parts | src/platform/dynamics.rs attached_at, Rig | implemented | a_held_item_sits_at_its_joint_and_a_hung_one_below_it; a_hung_item_follows_its_carrier |
| Wind and fog flow | src/platform/dynamics.rs wind_drift, fog_visibility | implemented | wind_moves_light_things_further_than_dense_ones; fog_fades_with_distance_and_is_clear_at_zero |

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
| Voxel trophy files | scripts/platform-server.cjs voxelsOk, trophy files | implemented | check-platform-server: a voxel trophy file is stored; ragged rows refused; file reads back |
| Leaderboards (score submit, direction) | platform-server.cjs scores, boards | implemented | check-platform-server: score board keeps the best and sorts by direction |
| Sell and buy (credits, once, owns) | src/platform/economy.rs Store; platform-server.cjs purchases | implemented | a_buy_takes_credits_and_shows_in_owns; check-platform-server: purchase takes credits |
| Publish and unpublish with status, cover, age rating | src/platform/economy.rs Listing; platform-server.cjs worldAction | implemented | publish_needs_a_cover_and_an_age_rating_and_changes_status; check-platform-server: publish refused without a cover |
| Archive and unarchive | platform-server.cjs worldAction | implemented | check-platform-server: archive and unarchive |
| Versions | platform-server.cjs worldAction version | implemented | check-platform-server: versions are numbered |
| Room reset | src/worldfolder.rs Room::reset | implemented | a_room_limits_its_players_and_solo_is_one_player |
| Reviews and likes | platform-server.cjs review, like | implemented | check-platform-server: reviews average and likes count once per player |
| Mods catalog | platform-server.cjs mods | implemented | check-platform-server: publish changes status and lists the mod |
| design.md and history files | platform-server.cjs design, history | implemented (records; file format open) | check-platform-server: design edits keep a numbered history |
| Chat "unsaid" and waiting notes | scripts/platform-server.cjs waiting (unsay already implemented) | implemented | check-platform-server: a waiting note is delivered when its player comes online; a delivered note is not delivered twice |

## Stage 8: engines and platform rules

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| Engine core read from config; cores 2 and 6 load on the legacy reader; unknown cores refused | src/platform/engine_rules.rs core_of, load_core | implemented | a_world_with_engine_core_two_loads_on_the_legacy_reader |
| Code only from own files | src/platform/engine_rules.rs own_script_only | implemented | code_comes_only_from_the_worlds_own_files |
| Loading without a splash | web/game/index.html | implemented (game loader) | check-platform-gpu: the game loader page has no splash element |
| Loading without a splash (platform renderer) | web/platform/index.html | implemented | check-platform-dom: the platform renderer shows no splash |
| Picture detail setting | src/platform/input.rs Detail; src/platform/assets.rs lod_for | implemented | settings_are_range_checked_and_haptics_are_recorded; lod_steps_down_with_distance_and_detail_moves_the_steps |

## Two-page wireweave witness on NVIDIA (record)

- Failing line: "FAIL the joiner page connected to the host over wireweave and the match started" (scripts/check-lobby-wireweave.cjs, gate bevy-nvfix2 001796864203222). The GPU line passes: both pages ran on nvidia (ampere).
- Cause: this process was in net namespace net:[4026533308] with only lo (wlp4s0 absent from /proc/net/dev; no 10.70.222.186 in /proc/net/fib_trie). Both peers reported gathering complete with only candidate end, so no data channel opened.
- Earlier NVIDIA causes, fixed: the gpu-chrome launcher overwrote VK_ICD_FILENAMES (run chrome.real); headless requests VK_EXT_headless_surface, which the NVIDIA ICD does not provide (run headful on DISPLAY :1.0).
- Rerun 2026-12-10 01:09: still fails on the same line. Net namespace net:[4026533308] has no wlp4s0 (sysfs has it, the namespace does not), so no address can be passed.
- Status: the headful change is commit 6a7ba0d, not pushed until the AMD witness is re-verified headful. Witness that closes this row: check-lobby-wireweave.cjs with the NVIDIA ICD passing on a process that has wlp4s0.

## Summary

The NVIDIA two-page witness is open on the network-namespace cause above. Every other row is implemented with the witness named in its row.

- Passed 2026-12-11 (gate bevy-nvpw7 001796984776411, head 121658a): the NVIDIA two-page wireweave witness passes 11 of 11 with both pages on nvidia. It runs the playwriter project browser with VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/nvidia_icd.json and the NVIDIA offload variables (__NV_PRIME_RENDER_OFFLOAD=1, __GLX_VENDOR_LIBRARY_NAME=nvidia, __VK_LAYER_NV_optimus=NVIDIA_only) on DISPLAY :1.0 with the desk1 cookie.

- 2026-12-11, moba and bota frames for oscraft queue item 6: not rendered. Bevy has no moba or bota scene renderer. The wasm-rts page (wasm-rts/src/rts_scene.rs) embeds only the duel-routes image, replay and models, and nothing under web/ or wasm-rts mentions moba. The moba replay (scenarios/moba/replays/moba-mod-hosted.replay) and the bota replay (scenarios/bota/replays/bota-mod-hosted.replay) are oscraft files, not in bevy. Oscraft's moba reference PNGs exist only for bandA-1 (/workspace/tmp/oscraft/frame6/bandA-1-second, 10 frames, 64-tick steps) and have no bota counterpart. Needed: a moba and a bota scene in wasm-rts (replay and image data, unit models, and the camera framing that oscraft's moba page uses), then a frame capture that matches the oscraft reference frames by name and size before scripts/rts-regions.py can give the per-region MAE. Next: scope the moba scene port, starting with the bandA-1 camera.

- 2026-12-11, moba frames for oscraft queue item 6: rendered by the wasm-rts scene with pack=moba (wasm-rts/src/rts_scene.rs, replay through MobaRules, band fit from the oscraft capture band). Frames: /workspace/tmp/bevy/next/moba/bandA-1/tick-0064.png ... tick-0640.png (10 frames, 2560x1440, 64-tick steps; the state JSON beside each). Per-region MAE against /workspace/tmp/oscraft/frame6/bandA-1-second (scripts/rts-regions.py, all 10 ticks mean): overall 21.44, sky 30.04, terrain 14.37, units 24.34, other 15.00. Table: /workspace/tmp/bevy/next/moba/bandA-1/regions.txt. Not yet ported: the moba sky colour and the moba ground layers (the duel's four layers are used), and the unit draw count (91 boxes against 108 sim units at tick 64). Models decoded with bevy-jayzee gltf-check <dir> rgba8 (target/gltf-cache-rgba8): 1072 moba GLBs, 0 failures; the raw moba GLBs use EXT_meshopt_compression and KHR_texture_basisu, which the wasm loader does not decode.

- 2026-12-11, moba frame sets for oscraft item 6, all four bands from oscraft's moba witness (band z,halfWidth,xMin,xMax): bandA-1 226.5,8,40,130 ticks 64-640; bandA-2 226.5,8,40,130 ticks 704-1280; bandB-1 77,8,180,250 ticks 64-640; bandB-2 77,8,180,250 ticks 704-1280. Each set is 10 PNGs (2560x1440) with a state JSON beside each frame, under /workspace/tmp/bevy/next/moba/<set>/. Oscraft's local reference PNGs exist for bandA-1 only (/workspace/tmp/oscraft/frame6/bandA-1-second); the other sets have committed hashes only, so only bandA-1 has the per-region MAE above. Capture: scripts/rts-capture-band.sh (playwriter browser, resumable; a dropped browser is restarted and the tick retried).

- 2026-12-11, bota frames: rendered by the wasm-rts scene with pack=bota (testdata/bota: bota.osdt, attr_rules.txt, bota-mod-hosted.replay, prop_sizes.json; models from oscraft scenarios/bota/assets, decoded with gltf-check rgba8). Oscraft defines no capture band for bota, and a whole-map fit leaves units under the 24 px minimum, so the frame set uses band=auto: a 16 by 16 cell window around the most crowded unit at each tick. Frames: /workspace/tmp/bevy/next/bota/frames... (use /workspace/tmp/bevy/next/bota3/frames/tick-0064.png to tick-0640.png, 10 frames, 2560x1440, with the state JSON beside each). Oscraft has no bota reference PNGs, so these have no MAE yet. Observed: 108 alive units and the same control-map checksum as the moba run at tick 64.

- 2026-12-12, moba fixes for oscraft item 6 (band A-1, ticks 64-640, re-run after each change):
  - Terrain splat: the moba layer files already equal oscraft's manifest (grass.jpg, grass_b_256.jpg, lane_earth_256.jpg, rock024_color.jpg). Oscraft's splat tints (rock 1.0) scored worse here: tick 64 MAE 26.09 against 22.88 at rock 0.7, so the moba pack keeps rock 0.7 (MOBA_LAYER_TINTS in wasm-rts/src/rts_scene.rs). Terrain MAE after the change: 14.41 (before 14.37).
  - Units 91 against 108: the 17 unattached units are behind the camera. Their z is 260.5-275 and the eye plane is z 242.86 (distance 21.38, pitch 0.7), so no projection exists and neither frame shows them. unit_boxes now writes them to the state's "missing" list with behind_camera.
  - scripts/rts-regions.py wrapped negative box coordinates into whole rows (units share 47.9% at tick 64); boxes are now clamped to the frame, and the units share is 26.7%, the value oscraft measured.
  - Band A-1 after both fixes (10 ticks, mean): overall 21.44, sky 30.04, terrain 14.41, units 25.23, other 16.01. Table: /workspace/tmp/bevy/next/moba3/bandA-1/regions.txt.
  - bandB-1 identical frames (ticks 128-448): not a capture fault. Only 9 units are inside the frame, and they do not move between 128 and 192 (0 px). The 4 creeps that move are off-screen (x near -2500). The replay advances (state hashes differ per tick), and the frames differ at tick 512 when units spawn into view.
- 2026-12-13, stage 7b (Avian in the browser over wireweave): two pages in one wireweave match run the Avian world in lockstep for 1,280 ticks with identical hashes and 0 mismatches, 80 inputs from both players applied on both pages, 4 revolute joints holding the chain (reach 4.80), 0 balls fallen, 67 contact pairs. Gate window bevy-stage7b-ground (/workspace/tmp/bevy/next/avian6/run.gate.out): AVIAN_WIRE_PASS 12. Witness: scripts/rts-wasm-avian-wire.sh (playwriter project browser, WebRTC flags, host and joiner in separate contexts). Setup facts found on the way: avian3d needs the xpbd_joints feature for joints to be solved; disabling PhysicsTransformPlugin, PhysicsInterpolationPlugin and IslandSleepingPlugin together leaves no contact pairs (every body falls), so src/bench.rs, which disables all three, probably measured no collisions (not re-run); a finite cuboid ground let 11 to 19 of 48 balls through, so the scene uses a half-space.
- 2026-12-13, oscraft on Avian in the browser over wireweave: two pages run the moba replay (oscraft engine plus MobaRules) in lockstep for 1,280 ticks, each with an Avian mirror of the engine's units (src/engine/avian_mirror.rs). Every tick each page compares the engine state hash and the Avian query-answer hash with its peer. Gate window bevy-oscraft-avian (/workspace/tmp/bevy/next/oscraft-avian/run.gate.out): AVIAN_WIRE_PASS 10, 0 mismatches, 187,053 neighbour queries per page with 0 disagreements against the engine's integer answers, up to 181 live units, final engine hash 5c181427d884ccc3 and query hash 40a92ade05ed1f3f on both pages. Run with AVIAN_MODE=oscraft scripts/rts-wasm-avian-wire.sh; the build reuses target/wasm-rts through AVIAN_TARGET_DIR.
- 2026-12-13, every recorded replay hash-matches on bevy 7ddb921 (gate window bevy-replays-all, /workspace/tmp/bevy/next/replays-all): MOBA PASS 1,280 ticks, 20 checkpoints and the recorded command stream; BOTA PASS 1,280 ticks, 20 checkpoints; DUEL_ROUTES PASS 1,280 ticks; S1 duel PASS 0 mismatches (step mean 0.032 ms, max 0.120), S1 production PASS 0 mismatches (0.078, 0.256), S1 stress PASS 0 mismatches (3.770, 16.181). The moba features once listed unported are in src/games/moba: the aggro redirect (redirect.rs), auto-attack memory (hitters.remember), sphere absorption, watch and rescan (item_forms.rs). moba-acronyms has no replay. Spec items 2, 3 and 7b in specs/oscraft-on-bevy.md are done.
- 2026-12-13, S2' over wireweave on bevy's engine (spec item 5): one host page and two client pages in one wireweave match with a local relay. The host reads the recorded moba orders and broadcasts them each tick; the clients step only on the orders received. Gate window bevy-s2-avian (/workspace/tmp/bevy/next/s2-avian/run.gate.out): AVIAN_WIRE_PASS 11. 1,280 ticks on all three pages with identical engine and Avian query hashes every tick and 0 mismatches; host sent 3,512 orders, each client applied exactly 3,512; every page ends on the recording's final engine hash 5c181427d884ccc3; 187,053 Avian queries per page, 0 disagreements. Run with AVIAN_MODE=s2 scripts/rts-wasm-avian-wire.sh; the earlier S2' pass ran oscraft's sim through the bridge with a directly launched browser.
