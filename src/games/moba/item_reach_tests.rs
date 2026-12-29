use jayzee_engine::bots::{BotWorld, LATE_SHOPPING, LUXURY_SHOPPING, SHOPPING};
use jayzee_engine::fixed::from_milli;
use jayzee_engine::status::effective_speed;

use super::action::ChatCommand;
use super::chat;
use super::game::{Out, WHOLE};
use super::item_speed_tests::{drop_from, wear};
use super::rules::Pack;
use super::spells::field::Field;
use super::store::sold_in_reach;

const LENS: &str = "aether_lens";
const LENS_REACH: i32 = 3906;
const LANCES: [&str; 2] = ["dragon_lance", "hurricane_pike"];
const LANCE_REACH: i32 = 2188;
const MANA_DRAIN: &str = "lion_mana_drain";
const CASTERS: [(Pack, &str, &str); 2] = [(Pack::Moba, "lion", "axe"), (Pack::Bota, "coomer", "lankdad")];
const SHOOTERS: [(Pack, &str, &str); 2] = [(Pack::Moba, "sniper", "axe"), (Pack::Bota, "tradwife", "lankdad")];
const FIGHTERS: [(Pack, &str, &str); 2] = [(Pack::Moba, "sven", "axe"), (Pack::Bota, "willie", "lankdad")];

fn seated((pack, hero, enemy): (Pack, &str, &str)) -> Field {
    Field::in_pack(pack, hero, enemy)
}

fn ability(f: &Field, name: &str) -> usize {
    f.w.ability_named(name).unwrap_or_else(|| panic!("the catalogue has {name}"))
}

fn cast_reach(f: &Field, name: &str) -> i32 {
    f.w.cast_range_of(f.caster, ability(f, name))
}

fn attack_reach(f: &Field) -> i32 {
    assert_eq!(f.w.range_sq[f.caster], jayzee_engine::fixed::mul(f.w.range_q[f.caster], f.w.range_q[f.caster]));
    f.w.range_q[f.caster]
}

#[test]
fn every_item_a_bot_shops_for_is_sold_beside_its_home() {
    for seats in FIGHTERS {
        let mut f = seated(seats);
        for seat in 0..10 {
            let (x, y) = f.w.home_of(seat).expect("a home");
            let mut steps = (-3..=3).flat_map(|dx| (-3..=3).map(move |dy| (dx, dy)));
            assert!(steps.any(|(dx, dy)| f.w.set_position(f.caster, x + dx * WHOLE as i32, y + dy * WHOLE as i32)), "the hero stands at the home of seat {seat}");
            let luxuries = LUXURY_SHOPPING.into_iter().flatten().flatten();
            for name in SHOPPING.into_iter().chain(LATE_SHOPPING.into_iter().flatten()).chain(luxuries) {
                assert!(sold_in_reach(&f.w, f.caster, name), "{name} for seat {seat}");
            }
        }
    }
}

#[test]
fn one_aether_lens_lengthens_a_spell_by_250_and_two_give_no_more() {
    for seats in CASTERS {
        let mut f = seated(seats);
        let bare = cast_reach(&f, "lion_impale");
        wear(&mut f, 0, LENS);
        assert_eq!(cast_reach(&f, "lion_impale"), bare + LENS_REACH);
        wear(&mut f, 1, LENS);
        assert_eq!(cast_reach(&f, "lion_impale"), bare + LENS_REACH);
        drop_from(&mut f, 0);
        assert_eq!(cast_reach(&f, "lion_impale"), bare + LENS_REACH, "the second one still counts");
        drop_from(&mut f, 1);
        assert_eq!(cast_reach(&f, "lion_impale"), bare);
    }
}

#[test]
fn an_aether_lens_brings_a_far_target_into_reach() {
    for seats in CASTERS {
        let mut f = seated(seats);
        let spell = ability(&f, "lion_impale");
        let (x, y) = (f.w.pos_x[f.caster], f.w.pos_y[f.caster]);
        let far = x + from_milli(cast_reach(&f, "lion_impale") + LENS_REACH / 2);
        assert!(!f.w.cast_in_range(f.caster, spell, far, y));
        wear(&mut f, 0, LENS);
        assert!(f.w.cast_in_range(f.caster, spell, far, y));
    }
}

#[test]
fn an_aether_lens_lengthens_only_the_item_spells_and_ultimates_the_map_names() {
    for seats in CASTERS {
        let mut f = seated(seats);
        let gained = |f: &mut Field, name: &str| {
            let bare = cast_reach(f, name);
            wear(f, 0, LENS);
            let worn = cast_reach(f, name);
            drop_from(f, 0);
            worn - bare
        };
        for name in ["item_dagon", "item_dagon_5", "item_sheepstick", "item_cyclone", "item_abyssal_blade", "lion_finger_of_death"] {
            assert_eq!(gained(&mut f, name), LENS_REACH, "{name}");
        }
        for name in ["item_blink", "item_glimmer_cape", "item_diffusal_blade", "item_tango", "beastmaster_primal_roar", "spirit_breaker_nether_strike"] {
            assert_eq!(gained(&mut f, name), 0, "{name}");
        }
    }
}

#[test]
fn a_dagon_reaches_from_600_to_800_by_its_level_and_250_farther_with_an_aether_lens() {
    let reaches = [("item_dagon", 9375), ("item_dagon_2", 10156), ("item_dagon_3", 10938), ("item_dagon_4", 11719), ("item_dagon_5", 12500)];
    for seats in CASTERS {
        let mut f = seated(seats);
        for (name, reach) in reaches {
            assert_eq!(cast_reach(&f, name), reach, "{name}");
        }
        wear(&mut f, 0, LENS);
        for (name, reach) in reaches {
            assert_eq!(cast_reach(&f, name), reach + LENS_REACH, "{name} with the lens");
        }
    }
}

#[test]
fn a_dagon_lengthens_no_spell() {
    for seats in CASTERS {
        let mut f = seated(seats);
        let bare = cast_reach(&f, "lion_impale");
        wear(&mut f, 0, "dagon_5");
        assert_eq!(cast_reach(&f, "lion_impale"), bare);
    }
}

fn drain_holds(seats: (Pack, &str, &str), worn: &[&str]) -> bool {
    let mut f = seated(seats);
    let spell = ability(&f, MANA_DRAIN);
    let ext = f.w.ext_of(spell);
    for (slot, name) in worn.iter().enumerate() {
        wear(&mut f, slot, name);
    }
    let (caster, foe) = (f.caster, f.foe);
    f.w.pos_x[foe] = f.w.pos_x[caster] + from_milli(ext.break_range + LENS_REACH / 2);
    f.w.pos_y[foe] = f.w.pos_y[caster];
    f.w.channel_ai[caster] = spell as i32;
    f.w.channel_target[caster] = foe as i32;
    f.w.channel_left[caster] = ext.period * 4 + 1;
    f.w.tick_channel(caster);
    f.w.channel_left[caster] > 0
}

#[test]
fn an_aether_lens_lets_a_mana_drain_hold_250_farther() {
    for seats in CASTERS {
        assert!(!drain_holds(seats, &[]));
        assert!(drain_holds(seats, &[LENS]));
    }
}

#[test]
fn a_dragon_lance_and_a_hurricane_pike_give_a_ranged_hero_140_once() {
    for seats in SHOOTERS {
        for lance in LANCES {
            let mut f = seated(seats);
            let bare = attack_reach(&f);
            wear(&mut f, 0, lance);
            assert_eq!(attack_reach(&f), bare + from_milli(LANCE_REACH), "{lance}");
            for (slot, other) in [(1, LANCES[0]), (2, LANCES[1])] {
                wear(&mut f, slot, other);
                assert_eq!(attack_reach(&f), bare + from_milli(LANCE_REACH), "{lance} with {other}");
            }
            for slot in 0..3 {
                drop_from(&mut f, slot);
            }
            assert_eq!(attack_reach(&f), bare);
        }
    }
}

#[test]
fn a_dragon_lance_and_a_hurricane_pike_give_a_melee_hero_no_reach() {
    for seats in FIGHTERS {
        for lance in LANCES {
            let mut f = seated(seats);
            let bare = attack_reach(&f);
            wear(&mut f, 0, lance);
            assert_eq!(attack_reach(&f), bare, "{lance}");
        }
    }
}

#[test]
fn the_reach_of_a_lance_follows_a_hero_between_melee_and_ranged_forms() {
    let changes = [
        ((Pack::Moba, "troll_warlord", "axe"), "troll_warlord_melee_form"),
        ((Pack::Moba, "terrorblade", "axe"), "terrorblade_demon_form"),
        ((Pack::Bota, "lankdad", "willie"), "terrorblade_demon_form"),
    ];
    for (seats, form) in changes {
        let own = seats.1;
        let mut plain = seated(seats);
        let mut armed = seated(seats);
        wear(&mut armed, 0, LANCES[0]);
        for kind in [own, form, own, form] {
            let index = plain.w.cat.unit_index(kind).expect("the kind is in the catalogue");
            assert!(plain.w.morph(plain.caster, index as u32) && armed.w.morph(armed.caster, index as u32));
            let gained = if plain.w.cat.unit_ext[index].melee { 0 } else { from_milli(LANCE_REACH) };
            assert_eq!(attack_reach(&armed) - attack_reach(&plain), gained, "{own} as {kind}");
        }
        drop_from(&mut armed, 0);
        assert_eq!(attack_reach(&armed), attack_reach(&plain), "{own} without the lance");
    }
}

fn image_reach(f: &mut Field) -> i32 {
    let (x, y) = (f.w.pos_x[f.caster], f.w.pos_y[f.caster]);
    let image = f.w.spawn_image(f.caster, x, y, 320, 28, 400).expect("an image");
    f.w.range_q[image]
}

#[test]
fn an_image_of_a_ranged_hero_shoots_as_far_as_its_lance_lets_it() {
    for seats in SHOOTERS {
        let mut f = seated(seats);
        let bare = image_reach(&mut f);
        wear(&mut f, 0, LANCES[0]);
        assert_eq!(image_reach(&mut f), bare + from_milli(LANCE_REACH));
    }
}

fn told_speed(f: &mut Field) -> i64 {
    f.r.out.clear();
    chat::command(&mut f.game(), 0, ChatCommand::MoveSpeed);
    let said = f.r.out.iter().find_map(|out| match out {
        Out::Message { text, .. } => text.rsplit(' ').next().map(str::to_owned),
        _ => None,
    });
    said.expect("an answer").parse().expect("a number")
}

#[test]
fn the_speed_command_tells_the_speed_with_items_rounded_to_the_nearest_point() {
    for seats in FIGHTERS {
        let mut f = seated(seats);
        let bare = told_speed(&mut f);
        wear(&mut f, 0, "boots");
        let booted = told_speed(&mut f);
        assert!((50..=51).contains(&(booted - bare)), "{bare} without boots, {booted} with them");
        wear(&mut f, 1, "manta");
        let point = f.game().rule("speed_point_q16");
        let exact = i64::from(effective_speed(&f.w, f.caster));
        let told = told_speed(&mut f);
        assert!((told * point - exact).abs() * 2 <= point, "{told} for {exact} of {WHOLE}");
        assert!(told > booted);
    }
}
