use std::collections::BTreeMap;

use jayzee_engine::inventory::{change_items, inventory_count, inventory_slot, item_kind, MAIN_SLOTS};
use jayzee_engine::spell::{S_SPEED, S_SPEED_PCT};
use jayzee_engine::status::{effective_speed, stat};

use super::game::WHOLE;
use super::rules::Pack;
use super::shops;
use super::spells::field::Field;
use super::store::{self, sellable_in_reach};

const LACE: &str = "wind_lace";
const LACE_SPEED: i32 = 20;
const BOOTS_SPEED: i32 = 49;
const SCEPTER_SPEED: i32 = 39;

pub(super) fn seated(pack: Pack) -> Field {
    match pack {
        Pack::Moba => Field::duel(),
        Pack::Bota => Field::in_pack(Pack::Bota, "willie", "lankdad"),
    }
}

fn item(f: &Field, name: &str) -> usize {
    f.w.cat.item_index(name).unwrap_or_else(|| panic!("the catalogue has {name}"))
}

pub(super) fn wear(f: &mut Field, slot: usize, name: &str) {
    let kind = item_kind(item(f, name));
    let at = f.caster * jayzee_engine::inventory::INV_SLOTS + slot;
    change_items(&mut f.w, f.caster, true, |w| {
        w.inv_kind[at] = kind;
        w.inv_count[at] = 1;
    });
}

pub(super) fn drop_from(f: &mut Field, slot: usize) {
    let (x, y) = (f.w.pos_x[f.caster], f.w.pos_y[f.caster]);
    assert!(f.w.drop_item_to_ground(f.caster, slot, x, y).is_ok(), "slot {slot} is dropped");
}

fn walk_to_seller(f: &mut Field, name: &str) {
    let hero = f.caster;
    let wanted = item(f, name);
    let shop = shops::nearest_seller(&f.game(), hero, name).expect("a shop sells it");
    let (x, y) = shops::place(shop);
    let steps = (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (dx, dy)));
    let reached = steps.into_iter().any(|(dx, dy)| {
        f.w.set_position(hero, x as i32 + dx * WHOLE as i32, y as i32 + dy * WHOLE as i32) && sellable_in_reach(&f.w, hero).contains(&wanted)
    });
    assert!(reached, "the hero stands beside a shop that sells {name}");
}

fn speed(f: &Field) -> i32 {
    stat(&f.w, f.caster, S_SPEED)
}

fn percent(f: &Field) -> i32 {
    stat(&f.w, f.caster, S_SPEED_PCT)
}

fn speed_wearing(pack: Pack, names: &[&str]) -> (i32, i32) {
    let mut f = seated(pack);
    let bare = (speed(&f), percent(&f));
    for (slot, name) in names.iter().enumerate() {
        wear(&mut f, slot, name);
    }
    (speed(&f) - bare.0, percent(&f) - bare.1)
}

#[test]
fn one_wind_lace_gives_twenty_and_six_give_no_more() {
    for pack in [Pack::Moba, Pack::Bota] {
        assert_eq!(speed_wearing(pack, &[LACE]), (LACE_SPEED, 0));
        assert_eq!(speed_wearing(pack, &[LACE; MAIN_SLOTS]), (LACE_SPEED, 0));
    }
}

fn shown_speed(f: &mut Field) -> i64 {
    let q16 = i64::from(effective_speed(&f.w, f.caster));
    q16.div_euclid(f.game().rule("speed_point_q16"))
}

#[test]
fn the_shown_speed_rises_by_twenty_with_a_wind_lace() {
    let mut f = seated(Pack::Moba);
    let bare = shown_speed(&mut f);
    wear(&mut f, 0, LACE);
    let laced = shown_speed(&mut f);
    assert!((20..=21).contains(&(laced - bare)), "{bare} without it, {laced} with it");
}

#[test]
fn a_wind_lace_adds_to_boots_and_to_a_scepter_of_divinity() {
    for pack in [Pack::Moba, Pack::Bota] {
        assert_eq!(speed_wearing(pack, &["boots", LACE]).0, BOOTS_SPEED + LACE_SPEED);
        assert_eq!(speed_wearing(pack, &[LACE, "cyclone"]).0, LACE_SPEED + SCEPTER_SPEED);
    }
}

#[test]
fn dropping_the_last_wind_lace_takes_the_twenty_away() {
    let mut f = seated(Pack::Moba);
    let bare = speed(&f);
    wear(&mut f, 0, LACE);
    wear(&mut f, 1, LACE);
    drop_from(&mut f, 0);
    assert_eq!(speed(&f), bare + LACE_SPEED, "the second one still counts");
    drop_from(&mut f, 1);
    assert_eq!(speed(&f), bare);
}

#[test]
fn two_pairs_of_boots_give_the_speed_of_the_faster_pair() {
    assert_eq!(speed_wearing(Pack::Moba, &["boots", "boots"]).0, BOOTS_SPEED);
    let fast = speed_wearing(Pack::Moba, &["travel_boots"]).0;
    assert!(fast > BOOTS_SPEED);
    assert_eq!(speed_wearing(Pack::Moba, &["boots", "travel_boots", "phase_boots"]).0, fast);
    assert_eq!(speed_wearing(Pack::Moba, &["travel_boots", "guardian_greaves"]).0, fast);
}

#[test]
fn the_speed_of_a_sange_and_yasha_does_not_add_to_a_yasha() {
    let both = speed_wearing(Pack::Moba, &["sange_and_yasha"]).1;
    assert!(both > speed_wearing(Pack::Moba, &["yasha"]).1);
    assert_eq!(speed_wearing(Pack::Moba, &["yasha", "sange_and_yasha"]).1, both);
}

#[test]
fn a_manta_style_gives_ten_percent_that_does_not_add_to_a_yasha() {
    for pack in [Pack::Moba, Pack::Bota] {
        for manta in ["manta", "manta_ranged"] {
            assert_eq!(speed_wearing(pack, &[manta]), (0, 10), "{manta}");
            assert_eq!(speed_wearing(pack, &["yasha", manta, manta]), (0, 10), "{manta} with a Yasha");
            assert_eq!(speed_wearing(pack, &[manta, "sange_and_yasha"]), speed_wearing(pack, &["sange_and_yasha"]), "{manta} with Sange and Yasha");
        }
    }
}

#[test]
fn a_wind_lace_still_builds_a_scepter_of_divinity_and_a_drum() {
    for pack in [Pack::Moba, Pack::Bota] {
        let f = seated(pack);
        for (built, parts) in [("cyclone", [LACE, "staff_of_wizardry", "void_stone"]), ("ancient_janggo", ["headdress", "belt_of_strength", LACE])] {
            let wanted = parts.map(|part| item(&f, part));
            let def = f.w.cat.items[item(&f, built)];
            assert!(wanted.iter().all(|&part| def.components.iter().any(|&held| usize::from(held) == part)), "{built}");
        }
    }
    let mut f = seated(Pack::Moba);
    let hero = f.caster;
    let player = f.w.player[hero];
    let (scepter, lace) = (item(&f, "cyclone"), item(&f, LACE));
    walk_to_seller(&mut f, "cyclone");
    wear(&mut f, 0, LACE);
    let (scepter_cost, lace_cost) = (f.w.cat.items[scepter].cost, f.w.cat.items[lace].cost);
    f.w.add_resources(player, scepter_cost, 0);
    let gold = f.w.gold(player);
    assert!(f.w.buy_item(hero, scepter));
    store::on_tick(&mut f.w, &mut BTreeMap::new());
    assert_eq!(f.w.gold(player), gold - (scepter_cost - lace_cost));
    assert_eq!((inventory_count(&f.w, hero, item_kind(lace)), inventory_count(&f.w, hero, item_kind(scepter))), (0, 1));
    assert!((0..MAIN_SLOTS).any(|slot| inventory_slot(&f.w, hero, slot).0 == item_kind(scepter)));
}
