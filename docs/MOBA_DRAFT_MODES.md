# Moba draft modes: port status

Source: oscraft scenarios/moba/draft.lua. Each mode is a pure model in src/games/moba/ with native tests; the lobby wiring (timers, claim phase, lobby messages) is not ported.

| Mode | Code | Status | Witness |
|---|---|---|---|
| random draft (rd) | src/games/moba/draft_random.rs | implemented | cargo test --lib draft_random |
| single draft (sd) | src/games/moba/draft_single.rs | implemented | single_draft_offers_one_hero_per_group_to_each_seat_and_settles_at_the_window |
| captains mode (cm) | src/games/moba/draft_captains.rs | implemented (model; bank timers and claim phase not ported) | captains_mode_runs_twenty_steps_with_the_first_side_chosen_at_random; only_the_captain_whose_turn_it_is_can_press_and_a_taken_hero_is_refused |
| random vote (rv) | src/games/moba/draft_vote.rs | implemented (model; the close timer is the caller's) | a_pick_goes_to_the_partner_seat_and_closing_refuses_more_picks; a_seat_with_no_seated_partner_cannot_pick |
| captains draft (cd) | src/games/moba/draft_cd.rs | implemented (model; standard and extended modes; bank timers and claim phase not ported) | every_standard_turn_is_played_and_the_bans_and_picks_add_up; every_extended_turn_is_played_with_six_bans_and_a_pool_of_forty_two; only_the_captain_on_turn_can_press_and_a_taken_card_is_refused |
| lobby wiring of all modes | — | open | the draft runs only in the native harness; the lobby does not call these models yet |
