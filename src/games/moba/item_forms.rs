use std::collections::BTreeMap;

use crate::engine::inventory::{item_def, INV_SLOTS};
use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;

const COURIER_KINDS: [&str; 22] = [
    "courier", "courier_penguin", "courier_raccoon", "courier_crab", "courier_seal", "courier_skink", "courier_dog",
    "courier_dune_worm", "courier_carrion_beetle", "courier_fel_boar", "courier_rabbit", "courier_pack_horse",
    "courier_flying", "courier_zeppelin", "courier_vulture", "courier_owl", "courier_viper", "courier_frost_wyrm", "courier_flying_panda",
    "courier_mini_pudge", "courier_grunt", "courier_pandaren",
];
const TECHIES_COURIER: &str = "courier_mini_techies";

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

fn restore_sphere(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, now: i64) {
    let due = i64::from(w.counter(u, "linken_due"));
    if due == 0 || now < due {
        return;
    }
    rules.emit(w, Command::SetCounter { unit: u, name: "linken_due".to_owned(), value: 0 });
    if !rules.unported.iter().any(|n| n.starts_with("item_forms restore_sphere")) {
        rules.unported.push("item_forms restore_sphere: the sphere recharge item swap is not ported".to_owned());
    }
}

fn watch(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, now: i64) {
    if rules.forms.seen.get(&u) != Some(&w.item_gen[u]) {
        rescan(rules, w, u);
    }
    let Some(flags) = rules.forms.info.get(&u).copied() else { return };
    if flags.armlet || flags.heart || flags.tranquil || flags.radiance {
        let note = "item_forms watch: armlet, heart, tranquil boots or radiance effects are not ported";
        if !rules.unported.iter().any(|n| n == note) {
            rules.unported.push(note.to_owned());
        }
    }
    restore_sphere(rules, w, u, now);
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let now = i64::from(w.ticks);
    rules.issued.push(Command::TakeBlocks {}.encode());
    let blocks = w.take_blocks();
    if !blocks.is_empty() {
        rules.unported.push(format!("item_forms absorb_blocks: {} blocks taken, the sphere absorption is not ported", blocks.len()));
    }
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
