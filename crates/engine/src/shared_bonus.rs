use super::data::types::Item;
use super::inventory::{ItemTotals, STAT_ATTACK_RANGE, STAT_CAST_RANGE, STAT_MOVE_SPEED, STAT_SPEED_PCT};

const ONE_LACE: [&str; 1] = ["wind_lace"];
const ONE_PAIR_OF_BOOTS: [&str; 11] = [
    "boots", "travel_boots", "travel_boots_2", "phase_boots", "power_treads", "power_treads_strength", "power_treads_intelligence",
    "arcane_boots", "tranquil_boots", "tranquil_boots_broken", "guardian_greaves",
];
const ONE_YASHA: [&str; 4] = ["yasha", "sange_and_yasha", "manta", "manta_ranged"];
const ONE_LENS: [&str; 1] = ["aether_lens"];
const ONE_LANCE: [&str; 2] = ["dragon_lance", "hurricane_pike"];
const FAMILIES: [&[&str]; 5] = [&ONE_LACE, &ONE_PAIR_OF_BOOTS, &ONE_YASHA, &ONE_LENS, &ONE_LANCE];
const SHARED: [usize; 4] = [STAT_MOVE_SPEED, STAT_SPEED_PCT, STAT_CAST_RANGE, STAT_ATTACK_RANGE];

pub fn is_shared(stat: usize) -> bool {
    SHARED.contains(&stat)
}

pub fn family_of(item: &str) -> Option<usize> {
    FAMILIES.iter().position(|names| names.contains(&item))
}

pub fn gives_shared(def: &Item) -> bool {
    SHARED.iter().any(|&stat| def.stats[stat] != 0)
}

pub fn only_for_ranged_wielders(item: &str) -> bool {
    ONE_LANCE.contains(&item)
}

#[derive(Default)]
pub struct BestPerFamily {
    best: [[i32; SHARED.len()]; FAMILIES.len()],
}

impl BestPerFamily {
    pub fn take_from(&mut self, family: usize, def: &mut Item) {
        for (best, stat) in self.best[family].iter_mut().zip(SHARED) {
            *best = (*best).max(def.stats[stat]);
            def.stats[stat] = 0;
        }
    }

    pub fn add_to(&self, sum: &mut ItemTotals) {
        for best in &self.best {
            for (value, stat) in best.iter().zip(SHARED) {
                sum[stat] = sum[stat].saturating_add(*value);
            }
        }
    }
}
