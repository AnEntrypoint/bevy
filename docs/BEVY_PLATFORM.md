# Bevy platform features: witness rows

Source: specs/bevy-platform-features.md (owner). Numbers from the reference are not requirements; the feature set is. Each row names the engine code and the witness that proves it; "open" rows have no code yet.

## Stage 1: world model

| Feature | Engine code | Status | Witness |
|---|---|---|---|
| World folder loads (things and their properties) | src/worldfolder.rs parse_things | implemented | a_world_folder_loads_its_things_with_their_properties |
| Save edits one block, other lines byte-identical | src/worldfolder.rs save_thing | implemented | a_save_edits_one_block_and_leaves_every_other_line_as_it_was |
| Second player sees shared state | src/worldfolder.rs Room::save, Room::text | implemented | a_second_player_sees_the_shared_state_a_first_player_saved |
| Live save without restart; moved and refused errors | src/worldfolder.rs Room::save, SaveError::Moved, SaveError::Refused | implemented | a_live_save_does_not_restart_the_room_and_a_moved_or_unknown_block_is_refused |
| Rooms: join, solo, reset, maxPlayers | src/worldfolder.rs Room::join, Room::solo, Room::reset | implemented | a_room_limits_its_players_and_solo_is_one_player |
| world.yml tool list | — | open | — |
| Schema types | — | open | — |
| Starts | — | open | — |
| Step loop (tools in list order) | — | open | — |
| Places (space and at) | — | open | — |
| Built-in properties as typed fields (at, size, rotation, color, velocity, ends, camera, player) | — | open (at and color are stored as text properties) | — |
| Per-player and private blocks | — | open | — |
| Build room | — | open | — |

Red check: a save that restarts the room or moves unrelated lines fails the witness a_live_save_does_not_restart_the_room_and_a_moved_or_unknown_block_is_refused and a_save_edits_one_block_and_leaves_every_other_line_as_it_was.

Stage 1 status: 5 of 13 rows implemented. Stage 1 stays open until the open rows have code and witnesses.
