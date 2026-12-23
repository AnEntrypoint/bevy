use super::fixed;
use super::inventory::{item_stat, touch, STAT_ATTACK_RANGE, STAT_CAST_RANGE};
use super::world::EngineWorld;

const LENGTHENED_ITEM_SPELLS: [&str; 13] = [
    "item_sheepstick", "item_orchid", "item_bloodthorn", "item_cyclone", "item_dagon", "item_dagon_2", "item_dagon_3", "item_dagon_4",
    "item_dagon_5", "item_rod_of_atos", "item_ethereal_blade", "item_abyssal_blade", "item_heavens_halberd",
];
const SPELLS_OF_FIXED_REACH: [&str; 2] = ["beastmaster_primal_roar", "spirit_breaker_nether_strike"];

fn is_lengthened(spell: &str) -> bool {
    if spell.starts_with("item_") { LENGTHENED_ITEM_SPELLS.contains(&spell) } else { !SPELLS_OF_FIXED_REACH.contains(&spell) }
}

impl EngineWorld {
    pub fn worn_cast_range(&self, caster: usize, ai: usize) -> i32 {
        let worn = item_stat(self, caster, STAT_CAST_RANGE);
        let lengthened = worn != 0 && self.cat.abilities.get(ai).is_some_and(|ability| is_lengthened(self.cat.name(ability.name)));
        if lengthened { worn } else { 0 }
    }

    pub fn is_ranged_wielder(&self, unit: usize) -> bool {
        let kind = self.type_of.get(unit).and_then(|&kind| usize::try_from(kind).ok());
        self.is_attributed(unit) && kind.and_then(|kind| self.cat.unit_ext.get(kind)).is_some_and(|ext| !ext.melee)
    }

    pub fn lengthen_image_reach(&mut self, image: usize, of: usize) {
        let worn = item_stat(self, of, STAT_ATTACK_RANGE);
        if worn != 0 {
            self.range_q[image] += fixed::from_milli(worn);
            self.range_sq[image] = fixed::mul(self.range_q[image], self.range_q[image]);
            touch(self, image);
        }
    }
}
