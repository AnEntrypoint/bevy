use std::collections::BTreeMap;

use jayzee_engine::bots::BotWorld;
use jayzee_engine::combat::strike::is_structure;
use jayzee_engine::ground::push_ground;
use jayzee_engine::combat::targeting::hostile;
use jayzee_engine::inventory::{item_def, INV_SLOTS};
use jayzee_engine::replay_commands::Command;
use jayzee_engine::world::EngineWorld;

use super::game::Game;
use super::rules::{MobaRules, TICKS_PER_SECOND};
use super::targeting::can_strike_pair;

const COURIER_KINDS: [&str; 22] = [
    "courier", "courier_penguin", "courier_raccoon", "courier_crab", "courier_seal", "courier_skink", "courier_dog",
    "courier_dune_worm", "courier_carrion_beetle", "courier_fel_boar", "courier_rabbit", "courier_pack_horse",
    "courier_flying", "courier_zeppelin", "courier_vulture", "courier_owl", "courier_viper", "courier_frost_wyrm", "courier_flying_panda",
    "courier_mini_pudge", "courier_grunt", "courier_pandaren",
];
const TECHIES_COURIER: &str = "courier_mini_techies";
const SPHERE_READY: &str = "sphere";
const SPHERE_RECHARGING: &str = "sphere_recharging";
const LINKEN_RECHARGE_TICKS: i64 = 16 * TICKS_PER_SECOND;
const ARMLET_DRAIN_Q16: i32 = 163840;
const HEART_RANGED_TICKS: u32 = 7 * TICKS_PER_SECOND as u32;
const HEART_MELEE_TICKS: u32 = 5 * TICKS_PER_SECOND as u32;
const TRANQUIL_BREAK_TICKS: u32 = 13 * TICKS_PER_SECOND as u32;
const TRANQUIL: &str = "tranquil_boots";
const TRANQUIL_BROKEN: &str = "tranquil_boots_broken";
const RADIANCE: &str = "radiance";
const RADIANCE_REACH_Q16: i32 = 11328 * 65536 / 1000;
const BLIND_EXTRA_TICKS: i64 = 4;
const HEART: &str = "heart";
const HEART_DISABLED: &str = "heart_disabled";

#[derive(Clone, Copy, Default)]
pub struct Flags {
    pub armlet: bool,
    pub heart: bool,
    pub tranquil: bool,
    pub radiance: bool,
}

#[derive(Default)]
pub struct State {
    pub info: BTreeMap<usize, Flags>,
    pub seen: BTreeMap<usize, u32>,
    pub couriers: Vec<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { info, seen, couriers } = self;
        info.remove(&unit);
        seen.remove(&unit);
        couriers.retain(|&courier| courier != unit);
    }
}

fn kind_name(w: &EngineWorld, u: usize) -> String {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default()
}

fn item_rows(w: &EngineWorld, u: usize) -> Vec<String> {
    (0..INV_SLOTS)
        .filter_map(|slot| {
            let key = u * INV_SLOTS + slot;
            if w.inv_count[key] == 0 {
                return None;
            }
            item_def(w, w.inv_kind[key]).map(|d| w.cat.name(d.name).to_owned())
        })
        .collect()
}

fn item_slots(w: &EngineWorld, u: usize, name: &str) -> Vec<(usize, u32)> {
    (0..INV_SLOTS)
        .filter_map(|slot| {
            let key = u * INV_SLOTS + slot;
            let count = w.inv_count[key];
            if count == 0 {
                return None;
            }
            item_def(w, w.inv_kind[key]).filter(|d| w.cat.name(d.name) == name).map(|_| (slot, count))
        })
        .collect()
}

fn item_index(w: &EngineWorld, name: &str) -> Option<usize> {
    w.cat.items.iter().position(|d| w.cat.name(d.name) == name)
}

pub fn track(rules: &mut MobaRules, w: &EngineWorld, u: usize) {
    if COURIER_KINDS.contains(&kind_name(w, u).as_str()) || kind_name(w, u) == TECHIES_COURIER {
        rules.forms.couriers.push(u);
    }
}

const RANGED_TWIN: [(&str, &str); 7] = [
    ("stout_shield", "stout_shield_ranged"),
    ("poor_mans_shield", "poor_mans_shield_ranged"),
    ("vanguard", "vanguard_ranged"),
    ("orb_of_venom", "orb_of_venom_ranged"),
    ("skadi", "skadi_ranged"),
    ("quelling_blade", "quelling_blade_ranged"),
    ("manta", "manta_ranged"),
];

fn ranged_twin(name: &str) -> Option<&'static str> {
    RANGED_TWIN.iter().find(|(melee, _)| *melee == name).map(|(_, ranged)| *ranged)
}

fn melee_of(name: &str) -> Option<&'static str> {
    RANGED_TWIN.iter().find(|(_, ranged)| *ranged == name).map(|(melee, _)| *melee)
}

fn ranged_form_wanted(w: &EngineWorld, u: usize, melee_name: &str) -> bool {
    if !w.is_hero(u) {
        return false;
    }
    if melee_name == "manta" && matches!(kind_name(w, u).as_str(), "terrorblade" | "lankdad") {
        return true;
    }
    is_ranged(w, u)
}

const COURIER_TWIN: [(&str, &str); 3] = [("gem", "gem_courier"), ("armlet", "armlet_courier"), ("armlet_on", "armlet_courier")];
const HERO_OF_COURIER: [(&str, &str); 2] = [("gem_courier", "gem"), ("armlet_courier", "armlet")];

fn courier_form(w: &EngineWorld, u: usize, name: &str) -> Option<&'static str> {
    if w.is_hero(u) {
        HERO_OF_COURIER.iter().find(|(courier, _)| *courier == name).map(|(_, base)| *base)
    } else {
        COURIER_TWIN.iter().find(|(base, _)| *base == name).map(|(_, courier)| *courier)
    }
}

const BKB_FORM_AT_STORE: [(i64, &str); 6] = [(0, "black_king_bar"), (9, "black_king_bar_9"), (8, "black_king_bar_8"), (7, "black_king_bar_7"), (6, "black_king_bar_6"), (5, "black_king_bar_5")];
const BKB_ITEMS: [&str; 6] = ["black_king_bar", "black_king_bar_9", "black_king_bar_8", "black_king_bar_7", "black_king_bar_6", "black_king_bar_5"];

fn black_king_bar_form(w: &EngineWorld, u: usize, name: &str) -> Option<&'static str> {
    if !w.is_hero(u) || !BKB_ITEMS.contains(&name) {
        return None;
    }
    let store = w.counter(u, "bkb_store");
    let expected = BKB_FORM_AT_STORE.iter().find(|(at, _)| *at == store).map(|(_, form)| *form)?;
    (expected != name).then_some(expected)
}

fn corrected_form(w: &EngineWorld, u: usize, name: &str) -> Option<&'static str> {
    if let Some(melee) = melee_of(name) {
        return if ranged_form_wanted(w, u, melee) { None } else { Some(melee) };
    }
    if let Some(ranged) = ranged_twin(name) {
        if ranged_form_wanted(w, u, name) {
            return Some(ranged);
        }
    }
    if let Some(form) = courier_form(w, u, name) {
        return Some(form);
    }
    black_king_bar_form(w, u, name)
}

fn item_rows_slots(w: &EngineWorld, u: usize) -> Vec<(usize, u32, String)> {
    (0..INV_SLOTS)
        .filter_map(|slot| {
            let key = u * INV_SLOTS + slot;
            let count = w.inv_count[key];
            if count == 0 {
                return None;
            }
            item_def(w, w.inv_kind[key]).map(|d| (slot, count, w.cat.name(d.name).to_owned()))
        })
        .collect()
}

const TREADS_STATE_FORM: [(i64, &str); 2] = [(1, "power_treads_strength"), (2, "power_treads_intelligence")];

fn treads_form(rules: &mut MobaRules, w: &mut EngineWorld, u: usize) -> Option<&'static str> {
    let state = w.counter(u, "treads_state");
    if state == 0 {
        return None;
    }
    rules.emit(w, Command::SetCounter { unit: u, name: "treads_state".to_owned(), value: 0 });
    TREADS_STATE_FORM.iter().find(|(at, _)| *at == state).map(|(_, form)| *form)
}

const DEATH_DROPS: [(&str, &str); 4] = [("rapier", "rapier"), ("rapier_undroppable", "rapier"), ("gem", "gem"), ("gem_courier", "gem")];

pub fn drop_death_items(w: &mut EngineWorld, unit: usize) {
    let (x, y) = (w.pos_x[unit], w.pos_y[unit]);
    let dropper = w.player[unit] + 1;
    for (slot, count, name) in item_rows_slots(w, unit) {
        let Some(ground_name) = DEATH_DROPS.iter().find(|(held, _)| *held == name).map(|(_, dropped)| *dropped) else { continue };
        let amount = count.max(1);
        let recorded = w.inv_owner[unit * INV_SLOTS + slot];
        let owner = if recorded == 0 { dropper } else { recorded };
        for _ in 0..amount {
            w.consume_item_charge(unit, slot);
        }
        let Some(kind) = item_index(w, ground_name) else { continue };
        let _ = push_ground(w, kind as u32 + 1, amount, x, y, owner);
    }
}

fn rapier_form(w: &EngineWorld, u: usize, slot: usize) -> Option<&'static str> {
    let recorded = w.inv_owner[u * INV_SLOTS + slot];
    if recorded == 0 {
        return None;
    }
    let owner = u8::try_from(recorded - 1).ok()?;
    hostile(w, owner, w.player[u]).then_some("rapier_undroppable")
}

fn rescan(rules: &mut MobaRules, w: &mut EngineWorld, u: usize) {
    let mut flags = Flags::default();
    let rows = item_rows_slots(w, u);
    for (slot, count, name) in rows {
        let form = match name.as_str() {
            "power_treads" => treads_form(rules, w, u),
            "rapier" => rapier_form(w, u, slot),
            _ => corrected_form(w, u, &name),
        };
        if let Some(target) = form {
            if let Some(item) = item_index(w, target) {
                rules.emit(w, Command::ReplaceItem { unit: u, slot, item, count });
            }
            continue;
        }
        match name.as_str() {
            "armlet_on" => flags.armlet = true,
            "heart" | "heart_disabled" => flags.heart = true,
            "tranquil_boots" | "tranquil_boots_broken" => flags.tranquil = true,
            "radiance" => flags.radiance = true,
            _ => {}
        }
    }
    rules.forms.info.insert(u, flags);
    rules.forms.seen.insert(u, w.item_gen[u]);
}

fn absorb_blocks(rules: &mut MobaRules, w: &mut EngineWorld, now: i64) {
    for (target, _, _) in w.take_blocks() {
        if w.alive[target] == 0 {
            continue;
        }
        let Some((slot, count)) = item_slots(w, target, SPHERE_READY).first().copied() else { continue };
        let Some(recharging) = item_index(w, SPHERE_RECHARGING) else { continue };
        rules.emit(w, Command::ReplaceItem { unit: target, slot, item: recharging, count });
        rules.emit(w, Command::SetCounter { unit: target, name: "linken_due".to_owned(), value: now + LINKEN_RECHARGE_TICKS });
    }
}

fn restore_sphere(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, now: i64) {
    let due = w.counter(u, "linken_due");
    if due == 0 || now < due {
        return;
    }
    rules.emit(w, Command::SetCounter { unit: u, name: "linken_due".to_owned(), value: 0 });
    let Some(ready) = item_index(w, SPHERE_READY) else { return };
    for (slot, count) in item_slots(w, u, SPHERE_RECHARGING) {
        rules.emit(w, Command::ReplaceItem { unit: u, slot, item: ready, count });
    }
}

fn is_ranged(w: &EngineWorld, u: usize) -> bool {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.unit_ext.get(k)).is_some_and(|e| !e.melee)
}

fn from_heroes_side(w: &EngineWorld, hitter: usize) -> bool {
    kind_name(w, hitter) == "roshan" || (0..w.n).any(|h| w.is_hero(h) && w.owner(h) == w.player[hitter])
}

fn hit_recently(w: &EngineWorld, unit: usize, window: u32, now: u32, qualifies: impl Fn(&EngineWorld, usize) -> bool) -> bool {
    w.hitters.recent(unit, window, now, w.n).into_iter().any(|h| {
        let h = h as usize;
        hostile(w, w.player[h], w.player[unit]) && qualifies(w, h)
    })
}

fn tick_heart(rules: &mut MobaRules, w: &mut EngineWorld, u: usize) {
    let window = if is_ranged(w, u) { HEART_RANGED_TICKS } else { HEART_MELEE_TICKS };
    let now = w.ticks;
    let disabled = hit_recently(w, u, window, now, from_heroes_side);
    let (from, to) = if disabled { (HEART, HEART_DISABLED) } else { (HEART_DISABLED, HEART) };
    let Some(target) = item_index(w, to) else { return };
    for (slot, count) in item_slots(w, u, from) {
        rules.emit(w, Command::ReplaceItem { unit: u, slot, item: target, count });
    }
}

fn tick_tranquil(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, now: i64) {
    if let Ok(target) = usize::try_from(w.strike_target[u]) {
        if target < w.n && can_strike_pair(w, u, target) {
            rules.emit(w, Command::SetCounter { unit: u, name: "tranquil_until".to_owned(), value: now + i64::from(TRANQUIL_BREAK_TICKS) });
        }
    }
    let tick = w.ticks;
    let broken = w.counter(u, "tranquil_until") > now || hit_recently(w, u, TRANQUIL_BREAK_TICKS, tick, |_, _| true);
    let (from, to) = if broken { (TRANQUIL, TRANQUIL_BROKEN) } else { (TRANQUIL_BROKEN, TRANQUIL) };
    let Some(target) = item_index(w, to) else { return };
    for (slot, count) in item_slots(w, u, from) {
        rules.emit(w, Command::ReplaceItem { unit: u, slot, item: target, count });
    }
}

fn blind_enemies(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, now: i64) {
    let until = now + TICKS_PER_SECOND + BLIND_EXTRA_TICKS;
    let (x, y) = (w.pos_x[u], w.pos_y[u]);
    for other in w.collect_units(x, y, RADIANCE_REACH_Q16) {
        if other != u && w.alive[other] != 0 && hostile(w, w.player[u], w.player[other]) && !is_structure(w, other) {
            rules.emit(w, Command::SetCounter { unit: other, name: "blind_until".to_owned(), value: until });
        }
    }
}

fn drain_armlet(w: &mut EngineWorld, u: usize) {
    if w.alive[u] == 0 {
        return;
    }
    let hp = w.hp[u];
    w.set_hp_within(u, hp - ARMLET_DRAIN_Q16);
}

fn watch(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, now: i64) {
    if rules.forms.seen.get(&u) != Some(&w.item_gen[u]) {
        rescan(rules, w, u);
    }
    let Some(flags) = rules.forms.info.get(&u).copied() else { return };
    if flags.armlet {
        drain_armlet(w, u);
    }
    if flags.heart {
        tick_heart(rules, w, u);
    }
    if flags.tranquil {
        tick_tranquil(rules, w, u, now);
    }
    if flags.radiance && now % TICKS_PER_SECOND == 0 {
        blind_enemies(rules, w, u, now);
    }
    restore_sphere(rules, w, u, now);
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let now = i64::from(w.ticks);
    rules.issued.push(Command::TakeBlocks {}.encode());
    absorb_blocks(rules, w, now);
    let heroes: Vec<usize> = (0..w.n).filter(|&u| w.alive[u] != 0 && w.attributed.is_attributed.get(u).copied().unwrap_or(0) != 0).collect();
    for hero in heroes {
        if w.alive[hero] != 0 {
            watch(rules, w, hero, now);
        }
    }
    let live: Vec<usize> = rules.forms.couriers.iter().copied().filter(|&c| w.alive[c] != 0).collect();
    rules.forms.couriers = live.clone();
    for courier in live {
        if rules.forms.seen.get(&courier) != Some(&w.item_gen[courier]) {
            rescan(rules, w, courier);
        }
    }
}

const ALIASES: [(&str, &[&str]); 22] = [
    ("stout_shield", &["stout_shield_ranged"]),
    ("poor_mans_shield", &["poor_mans_shield_ranged"]),
    ("vanguard", &["vanguard_ranged"]),
    ("orb_of_venom", &["orb_of_venom_ranged"]),
    ("skadi", &["skadi_ranged"]),
    ("quelling_blade", &["quelling_blade_ranged"]),
    ("manta", &["manta_ranged"]),
    ("diffusal_blade", &["diffusal_blade_empty"]),
    ("diffusal_blade_2", &["diffusal_blade_2_empty"]),
    ("ancient_janggo", &["ancient_janggo_empty"]),
    ("ring_of_basilius", &["ring_of_basilius_normal"]),
    ("ring_of_aquila", &["ring_of_aquila_normal"]),
    ("tranquil_boots", &["tranquil_boots_broken"]),
    ("heart", &["heart_disabled"]),
    ("sphere", &["sphere_recharging"]),
    ("power_treads", &["power_treads_strength", "power_treads_intelligence"]),
    ("armlet", &["armlet_on", "armlet_courier"]),
    ("radiance", &["radiance_off"]),
    ("monkey_king_bar", &["monkey_king_bar_inactive"]),
    ("black_king_bar", &["black_king_bar_9", "black_king_bar_8", "black_king_bar_7", "black_king_bar_6", "black_king_bar_5"]),
    ("rapier", &["rapier_undroppable"]),
    ("gem", &["gem_courier"]),
];

pub fn held_alias(base: &str, holds: impl Fn(&str) -> bool) -> Option<&'static str> {
    let (_, aliases) = ALIASES.iter().find(|(name, _)| *name == base)?;
    aliases.iter().copied().find(|alias| holds(alias))
}

pub fn alternate_parts(item: &str, component: &str) -> &'static [(&'static str, i64)] {
    match (item, component) {
        ("power_treads", "boots_of_elves") => &[("belt_of_strength", 1), ("robe", 2)],
        _ => &[],
    }
}

pub fn recharge_of(item: &str) -> Option<(&'static str, i64)> {
    (item == "ancient_janggo").then_some(("ancient_janggo_empty", 875))
}

pub fn note_treads_state(g: &mut Game, unit: usize, state: i64) {
    g.set_counter(unit, "treads_state", state);
}

const TRANSFER_ABILITY: &str = "item_sphere_transfer";
const ALCHEMIST_SCEPTER: &str = "item_ultimate_scepter_alchemist";
const ALCHEMIST_SCEPTER_ITEM: &str = "ultimate_scepter_alchemist";
pub(super) const BLESSED: &str = "scepter_blessed";
const SCEPTER_BIT: i64 = 0;
const BLESSING: [(usize, i64); 5] = [(22, 10), (23, 10), (24, 10), (2, 200), (15, 150)];
const BKB_FIRST_STORE: i64 = 9;
const BKB_LAST_STORE: i64 = 4;

fn allied_hero(g: &Game, caster: usize, target: Option<usize>) -> Option<usize> {
    target.filter(|&unit| g.alive(unit) && g.is_attributed(unit) && !g.hostile(g.owner(caster), g.owner(unit)))
}

pub fn can_bless(g: &Game, caster: usize, target: Option<usize>) -> bool {
    allied_hero(g, caster, target).is_some_and(|unit| g.counter(unit, BLESSED) == 0)
}

pub fn can_transfer(g: &Game, caster: usize, target: Option<usize>) -> bool {
    allied_hero(g, caster, target).is_some_and(|unit| unit != caster)
}

fn transfer_block(g: &mut Game, caster: usize) {
    let aimed = g.cast_target(caster);
    if !can_transfer(g, caster, aimed) {
        return;
    }
    let Some(target) = aimed else { return };
    let Some(row) = g.unit_items(caster).into_iter().find(|row| row.name == SPHERE_READY) else { return };
    let due = g.ticks() + LINKEN_RECHARGE_TICKS;
    g.cmd_replace_item(caster, row.slot, SPHERE_RECHARGING, row.count);
    g.set_counter(caster, "linken_due", due);
    g.set_spell_block(target, LINKEN_RECHARGE_TICKS);
}

pub fn is_blessed(g: &Game, unit: usize) -> bool {
    g.counter(unit, BLESSED) != 0
}

pub fn add_blessing(g: &mut Game, unit: usize) {
    for (code, bonus) in BLESSING {
        g.add_stat(unit, code, bonus);
    }
}

fn bless(g: &mut Game, caster: usize) {
    let aimed = g.cast_target(caster);
    if !can_bless(g, caster, aimed) {
        return;
    }
    let Some(target) = aimed else { return };
    g.set_counter(target, BLESSED, 1);
    g.set_upgrade_bit(target, SCEPTER_BIT, true);
    add_blessing(g, target);
    if let Some(row) = g.unit_items(caster).into_iter().find(|row| row.name == ALCHEMIST_SCEPTER_ITEM) {
        g.consume_item_charge(caster, row.slot);
    }
}

fn cast_black_king_bar(g: &mut Game, caster: usize) {
    let store = match g.counter(caster, "bkb_store") {
        0 => BKB_FIRST_STORE,
        held => (held - 1).max(BKB_LAST_STORE),
    };
    g.set_counter(caster, "bkb_store", store);
    g.clear_status(caster, "spell_immunity");
    g.apply_status(caster, "spell_immunity", (store + 1) * TICKS_PER_SECOND);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        ALCHEMIST_SCEPTER => bless(g, caster),
        TRANSFER_ABILITY => transfer_block(g, caster),
        _ if ability.strip_prefix("item_").is_some_and(|item| BKB_ITEMS.contains(&item)) && g.is_attributed(caster) => {
            cast_black_king_bar(g, caster);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;
    use jayzee_engine::adapter::load_native;
    use crate::shell::seam::Engine;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");

    #[test]
    fn each_black_king_bar_cast_lasts_a_second_less_down_to_five() {
        let mut f = Field::duel();
        let caster = f.caster;
        let mut seconds = Vec::new();
        for _ in 0..7 {
            on_cast(&mut f.game(), caster, "item_black_king_bar");
            seconds.push(f.game().status_left(caster, "spell_immunity") / TICKS_PER_SECOND);
        }
        assert_eq!(seconds, [10, 9, 8, 7, 6, 5, 5]);
    }

    #[test]
    fn a_scepter_blesses_an_allied_hero_once_and_never_an_enemy_or_a_creep() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        assert!(can_bless(&f.game(), caster, Some(caster)));
        assert!(!can_bless(&f.game(), caster, Some(foe)), "an enemy is not blessed");
        assert!(!can_bless(&f.game(), caster, None));
        f.game().set_counter(caster, BLESSED, 1);
        assert!(!can_bless(&f.game(), caster, Some(caster)), "a hero is blessed once");
    }

    #[test]
    fn a_sphere_is_not_passed_to_its_own_carrier_or_to_an_enemy() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        assert!(!can_transfer(&f.game(), caster, Some(caster)));
        assert!(!can_transfer(&f.game(), caster, Some(foe)));
        assert!(!can_transfer(&f.game(), caster, None));
    }

    #[test]
    fn a_held_form_stands_in_for_its_base_item() {
        assert_eq!(held_alias("power_treads", |name| name == "power_treads_intelligence"), Some("power_treads_intelligence"));
        assert_eq!(held_alias("power_treads", |_| false), None);
        assert_eq!(held_alias("boots", |_| true), None);
        assert_eq!(alternate_parts("power_treads", "boots_of_elves"), [("belt_of_strength", 1), ("robe", 2)]);
        assert_eq!(recharge_of("ancient_janggo"), Some(("ancient_janggo_empty", 875)));
    }

    #[test]
    fn a_heart_is_disabled_by_a_hero_hit_inside_its_window_and_restored_after() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0, 1]);
        let victim = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let attacker = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 1).expect("a hero of player 1");
        let heart = item_index(&w, HEART).expect("the moba catalog has a heart");
        assert!(w.grant_item(victim, heart, 1));
        let window = if is_ranged(&w, victim) { HEART_RANGED_TICKS } else { HEART_MELEE_TICKS };

        let mut rules = MobaRules::default();
        let start = w.ticks;
        watch(&mut rules, &mut w, victim, i64::from(start));
        assert!(item_rows(&w, victim).contains(&HEART.to_owned()), "an unhit heart stays active");

        w.hitters.remember(victim, attacker as i32, w.ticks);
        let hit_at = i64::from(w.ticks);
        watch(&mut rules, &mut w, victim, hit_at);
        assert!(item_rows(&w, victim).contains(&HEART_DISABLED.to_owned()), "a hero hit inside the window disables it");
        assert!(!item_rows(&w, victim).contains(&HEART.to_owned()));

        w.ticks = start + window + 1;
        let lapsed_at = i64::from(w.ticks);
        watch(&mut rules, &mut w, victim, lapsed_at);
        assert!(item_rows(&w, victim).contains(&HEART.to_owned()), "it is restored once the window has passed");
        assert!(!item_rows(&w, victim).contains(&HEART_DISABLED.to_owned()));
    }

    #[test]
    fn tranquil_boots_break_on_a_strike_or_a_hit_and_restore_after_the_break() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0, 1]);
        let victim = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let attacker = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 1).expect("a hero of player 1");
        let boots = item_index(&w, TRANQUIL).expect("the moba catalog has tranquil boots");
        assert!(w.grant_item(victim, boots, 1));

        let mut rules = MobaRules::default();
        let start = i64::from(w.ticks);
        watch(&mut rules, &mut w, victim, start);
        assert!(item_rows(&w, victim).contains(&TRANQUIL.to_owned()), "unhit tranquil boots stay active");

        w.pos_x[attacker] = w.pos_x[victim];
        w.pos_y[attacker] = w.pos_y[victim];
        w.strike_target[victim] = attacker as i32;
        let struck_at = i64::from(w.ticks);
        watch(&mut rules, &mut w, victim, struck_at);
        w.strike_target[victim] = -1;
        assert!(item_rows(&w, victim).contains(&TRANQUIL_BROKEN.to_owned()), "a strike breaks the boots");

        let lapsed = struck_at + i64::from(TRANQUIL_BREAK_TICKS);
        w.ticks = lapsed as u32;
        watch(&mut rules, &mut w, victim, lapsed);
        assert!(item_rows(&w, victim).contains(&TRANQUIL.to_owned()), "they are restored once the break has passed");

        w.hitters.remember(victim, attacker as i32, w.ticks);
        let hit_at = i64::from(w.ticks);
        watch(&mut rules, &mut w, victim, hit_at);
        assert!(item_rows(&w, victim).contains(&TRANQUIL_BROKEN.to_owned()), "a hostile hit breaks the boots");

        let hit_lapsed = hit_at + i64::from(TRANQUIL_BREAK_TICKS) + 1;
        w.ticks = hit_lapsed as u32;
        watch(&mut rules, &mut w, victim, hit_lapsed);
        assert!(item_rows(&w, victim).contains(&TRANQUIL.to_owned()), "and restored after the window");
    }

    #[test]
    fn radiance_blinds_hostile_units_in_reach_on_each_whole_second() {
        use super::super::externals::blind_miss;
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0, 1]);
        let carrier = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let enemy = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 1).expect("a hero of player 1");
        let radiance = item_index(&w, RADIANCE).expect("the moba catalog has radiance");
        assert!(w.grant_item(carrier, radiance, 1));
        w.pos_x[enemy] = w.pos_x[carrier];
        w.pos_y[enemy] = w.pos_y[carrier];

        let mut rules = MobaRules::default();
        let whole_second = (i64::from(w.ticks) / TICKS_PER_SECOND + 1) * TICKS_PER_SECOND;
        w.ticks = whole_second as u32;
        watch(&mut rules, &mut w, carrier, whole_second);
        assert_eq!(w.counter(enemy, "blind_until"), whole_second + TICKS_PER_SECOND + BLIND_EXTRA_TICKS);
        assert_eq!(w.counter(carrier, "blind_until"), 0, "the carrier is not blinded");
        assert_eq!(blind_miss(&w, enemy), 11141, "a blinded enemy misses");

        w.set_counter(enemy, "blind_until", 0);
        let off_second = whole_second + 1;
        w.ticks = off_second as u32;
        watch(&mut rules, &mut w, carrier, off_second);
        assert_eq!(w.counter(enemy, "blind_until"), 0, "nothing is applied off a whole second");

        w.set_counter(enemy, "blind_until", whole_second + TICKS_PER_SECOND + BLIND_EXTRA_TICKS);
        w.ticks = (whole_second + TICKS_PER_SECOND + BLIND_EXTRA_TICKS) as u32;
        assert_eq!(blind_miss(&w, enemy), 0, "the blind ends when its counter is no longer ahead of the tick");
    }

    #[test]
    fn a_melee_hero_gets_melee_forms_and_a_ranged_hero_gets_ranged_forms() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let shield = item_index(&w, "stout_shield").expect("the moba catalog has stout_shield");
        let ranged_bulwark = item_index(&w, "poor_mans_shield_ranged").expect("the moba catalog has poor_mans_shield_ranged");
        assert!(w.grant_item(hero, shield, 1));
        assert!(w.grant_item(hero, ranged_bulwark, 1));

        let mut rules = MobaRules::default();
        let now = i64::from(w.ticks);
        watch(&mut rules, &mut w, hero, now);
        let names = item_rows(&w, hero);
        if is_ranged(&w, hero) {
            assert!(names.contains(&"stout_shield_ranged".to_owned()), "a ranged hero's melee shield becomes its ranged form");
            assert!(names.contains(&"poor_mans_shield_ranged".to_owned()), "a ranged hero keeps the ranged form");
            assert!(!names.contains(&"stout_shield".to_owned()));
        } else {
            assert!(names.contains(&"stout_shield".to_owned()), "a melee hero keeps the melee shield");
            assert!(names.contains(&"poor_mans_shield".to_owned()), "a melee hero's ranged form becomes its melee form");
            assert!(!names.contains(&"poor_mans_shield_ranged".to_owned()));
        }
    }

    #[test]
    fn courier_twins_swap_to_the_hero_form_for_a_hero_and_to_the_courier_form_otherwise() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let creep = (0..w.n).find(|&u| w.alive[u] != 0 && !w.is_hero(u) && w.owner(u) == 0).expect("a non-hero unit of player 0");
        let courier_gem = item_index(&w, "gem_courier").expect("the moba catalog has gem_courier");
        let gem = item_index(&w, "gem").expect("the moba catalog has gem");
        assert!(w.grant_item(hero, courier_gem, 1));
        assert!(w.grant_item(creep, gem, 1));

        let mut rules = MobaRules::default();
        let now = i64::from(w.ticks);
        watch(&mut rules, &mut w, hero, now);
        assert!(item_rows(&w, hero).contains(&"gem".to_owned()), "a hero's courier gem becomes the hero gem");
        assert!(!item_rows(&w, hero).contains(&"gem_courier".to_owned()));

        rescan(&mut rules, &mut w, creep);
        assert!(item_rows(&w, creep).contains(&"gem_courier".to_owned()), "a courier's gem becomes the courier gem");
        assert!(!item_rows(&w, creep).contains(&"gem".to_owned()));
    }

    #[test]
    fn black_king_bar_takes_the_form_for_its_store_counter() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let bkb = item_index(&w, "black_king_bar").expect("the moba catalog has black_king_bar");
        assert!(w.grant_item(hero, bkb, 1));

        let mut rules = MobaRules::default();
        w.set_counter(hero, "bkb_store", 9);
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"black_king_bar_9".to_owned()), "a store of 9 takes the 9 form");
        assert!(!item_rows(&w, hero).contains(&"black_king_bar".to_owned()));

        w.set_counter(hero, "bkb_store", 0);
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"black_king_bar".to_owned()), "a store of 0 takes the base form again");
        assert!(!item_rows(&w, hero).contains(&"black_king_bar_9".to_owned()));
    }

    #[test]
    fn power_treads_take_the_form_for_their_state_and_reset_it() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let treads = item_index(&w, "power_treads").expect("the moba catalog has power_treads");
        assert!(w.grant_item(hero, treads, 1));

        let mut rules = MobaRules::default();
        w.set_counter(hero, "treads_state", 2);
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"power_treads_intelligence".to_owned()), "state 2 takes the intelligence form");
        assert!(!item_rows(&w, hero).contains(&"power_treads".to_owned()));
        assert_eq!(w.counter(hero, "treads_state"), 0, "the state is reset once it is used");
    }

    #[test]
    fn a_rapier_owned_by_an_enemy_becomes_undroppable_and_an_own_one_stays() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0, 1]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let rapier = item_index(&w, "rapier").expect("the moba catalog has a rapier");
        assert!(item_index(&w, "rapier_undroppable").is_some(), "the moba catalog has rapier_undroppable");
        assert!(w.grant_item(hero, rapier, 1));
        let slot = item_slots(&w, hero, "rapier")[0].0;

        let mut rules = MobaRules::default();
        w.set_item_owner(hero, slot, 0).expect("own the rapier");
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"rapier".to_owned()), "a rapier its owner is allied to stays droppable");

        w.set_item_owner(hero, slot, 1).expect("an enemy owns the rapier");
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"rapier_undroppable".to_owned()), "a rapier an enemy owns is undroppable");
        assert!(!item_rows(&w, hero).contains(&"rapier".to_owned()));
    }

    #[test]
    fn a_rapier_an_enemy_owns_stays_undroppable_after_a_drop_and_pickup() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0, 1]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let rapier = item_index(&w, "rapier").expect("the moba catalog has a rapier");
        assert!(w.grant_item(hero, rapier, 1));
        let slot = item_slots(&w, hero, "rapier")[0].0;
        w.set_item_owner(hero, slot, 1).expect("an enemy owns the rapier");

        let (x, y) = (w.pos_x[hero], w.pos_y[hero]);
        let ground = w.drop_item_to_ground(hero, slot, x, y).expect("the rapier drops to the ground");
        w.pickup_ground_item(hero, ground).expect("the hero picks it up again");

        let mut rules = MobaRules::default();
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"rapier_undroppable".to_owned()), "a picked-up rapier keeps the enemy owner from the ground");
        assert!(!item_rows(&w, hero).contains(&"rapier".to_owned()));
    }

    #[test]
    fn a_dead_heros_enemy_owned_rapier_drops_with_its_owner_and_stays_undroppable_when_picked_up() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0, 1]);
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let rapier = item_index(&w, "rapier").expect("the moba catalog has a rapier");
        assert!(w.grant_item(hero, rapier, 1));
        let slot = item_slots(&w, hero, "rapier")[0].0;
        w.set_item_owner(hero, slot, 1).expect("an enemy owns the rapier");

        w.alive[hero] = 0;
        drop_death_items(&mut w, hero);
        let kind = item_index(&w, "rapier").expect("rapier") as u32 + 1;
        let dropped = w.ground.items.iter().find(|g| g.kind == kind).copied().expect("the death drop lands on the ground");
        assert_eq!(dropped.owner, 2, "the drop keeps the enemy owner the rapier had");
        assert_eq!((dropped.x, dropped.y), (w.pos_x[hero], w.pos_y[hero]), "the drop is at the death position");

        w.alive[hero] = 1;
        w.pickup_ground_item(hero, dropped.id).expect("the hero picks the rapier up");
        let mut rules = MobaRules::default();
        rescan(&mut rules, &mut w, hero);
        assert!(item_rows(&w, hero).contains(&"rapier_undroppable".to_owned()), "a picked-up enemy rapier is undroppable");
    }

    #[test]
    fn an_armlet_drains_a_fixed_amount_of_hit_points_on_each_watch() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, &[0]);
        let unit = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_hero(u) && w.owner(u) == 0).expect("a hero of player 0");
        let armlet = item_index(&w, "armlet_on").expect("the moba catalog has an active armlet");
        assert!(w.grant_item(unit, armlet, 1));
        w.hp[unit] = w.hp_max[unit];
        let before = w.hp[unit];

        let mut rules = MobaRules::default();
        let now = i64::from(w.ticks);
        watch(&mut rules, &mut w, unit, now);
        assert_eq!(w.hp[unit], before - ARMLET_DRAIN_Q16);
        watch(&mut rules, &mut w, unit, now);
        assert_eq!(w.hp[unit], before - 2 * ARMLET_DRAIN_Q16);
    }

    #[test]
    fn a_block_on_a_sphere_swaps_it_for_the_recharging_form_and_restores_it_when_due() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        let unit = (0..w.n).find(|&u| w.alive[u] != 0).expect("a live unit");
        let sphere = item_index(&w, SPHERE_READY).expect("the moba catalog has a sphere");
        assert!(item_index(&w, SPHERE_RECHARGING).is_some(), "the moba catalog has a recharging sphere");
        assert!(w.grant_item(unit, sphere, 1));
        assert_eq!(item_slots(&w, unit, SPHERE_READY).len(), 1);

        let mut rules = MobaRules::default();
        let now = i64::from(w.ticks);
        w.logs.push_block(unit as u32, 0, 0);
        on_tick(&mut rules, &mut w);

        assert!(item_slots(&w, unit, SPHERE_READY).is_empty(), "the sphere is swapped away on a block");
        assert_eq!(item_slots(&w, unit, SPHERE_RECHARGING).len(), 1);
        assert_eq!(w.counter(unit, "linken_due"), now + LINKEN_RECHARGE_TICKS);

        let due = now + LINKEN_RECHARGE_TICKS;
        restore_sphere(&mut rules, &mut w, unit, due - 1);
        assert_eq!(item_slots(&w, unit, SPHERE_RECHARGING).len(), 1, "no restore before the counter is due");

        restore_sphere(&mut rules, &mut w, unit, due);
        assert!(item_slots(&w, unit, SPHERE_RECHARGING).is_empty(), "the recharging form is swapped back");
        assert_eq!(item_slots(&w, unit, SPHERE_READY).len(), 1);
        assert_eq!(w.counter(unit, "linken_due"), 0);
    }
}
