use std::collections::BTreeMap;

use crate::engine::inventory::{item_def, INV_SLOTS};
use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::rules::{MobaRules, TICKS_PER_SECOND};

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

fn rescan(rules: &mut MobaRules, w: &EngineWorld, u: usize) {
    let mut flags = Flags::default();
    let rows = item_rows(w, u);
    if !rows.is_empty() && !rules.unported.iter().any(|n| n.starts_with("item_forms corrected_form")) {
        rules.unported.push("item_forms corrected_form: the form correction tables and the form swap are not ported".to_owned());
    }
    for name in &rows {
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
    if flags.heart || flags.tranquil || flags.radiance {
        let note = "item_forms watch: heart, tranquil boots or radiance effects are not ported";
        if !rules.unported.iter().any(|n| n == note) {
            rules.unported.push(note.to_owned());
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::adapter::load_native;
    use crate::shell::seam::Engine;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");

    #[test]
    fn an_armlet_drains_a_fixed_amount_of_hit_points_on_each_watch() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        let unit = (0..w.n).find(|&u| w.alive[u] != 0).expect("a live unit");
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
