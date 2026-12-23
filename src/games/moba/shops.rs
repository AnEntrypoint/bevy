use std::collections::BTreeSet;

use super::game::{milli, Game};

pub struct Shop {
    pub name: &'static str,
    pub tag: u8,
    pub x_milli: i32,
    pub y_milli: i32,
    pub items: &'static [&'static str],
}

pub const SHOPS: &[Shop] = &[
    Shop { name: "Black Market", tag: 1, x_milli: 63625, y_milli: 270688, items: &["bloodthorn", "dragon_lance", "echo_sabre", "faerie_fire", "glimmer_cape", "hurricane_pike", "lotus_orb", "moon_shard", "octarine_core", "silver_edge", "solar_crest"] },
    Shop { name: "Trophy Dealer", tag: 1, x_milli: 63688, y_milli: 266734, items: &["blight_stone", "spirit_vessel", "tome_of_knowledge", "wind_lace"] },
    Shop { name: "Cache of the Quel'thelan", tag: 1, x_milli: 55500, y_milli: 274500, items: &["blink", "boots", "cloak", "gem", "ghost", "gloves", "lifesteal", "ring_of_health", "ring_of_regen", "shadow_amulet", "sobi_mask", "void_stone"] },
    Shop { name: "Weapons Dealer", tag: 1, x_milli: 49500, y_milli: 267500, items: &["blades_of_attack", "broadsword", "chainmail", "claymore", "helm_of_iron_will", "javelin", "mithril_hammer", "orb_of_venom", "quarterstaff", "quelling_blade", "ring_of_protection", "stout_shield", "stout_shield_ranged"] },
    Shop { name: "Sena The Accessorizer", tag: 1, x_milli: 49500, y_milli: 270500, items: &["belt_of_strength", "blade_of_alacrity", "boots_of_elves", "branches", "circlet", "gauntlets", "magic_stick", "mantle", "ogre_axe", "robe", "slippers", "staff_of_wizardry"] },
    Shop { name: "Ancient of Wonders", tag: 1, x_milli: 59500, y_milli: 274500, items: &["bottle", "clarity", "courier", "dust", "enchanted_mango", "flask", "flying_courier", "smoke_of_deceit", "tango", "tpscroll", "ward_observer", "ward_sentry"] },
    Shop { name: "Arcane Sanctum", tag: 1, x_milli: 55563, y_milli: 262500, items: &["aeon_disk", "aether_lens", "aghanims_shard", "angels_demise", "arcane_blink", "basher", "blitz_knuckles", "blood_grenade", "boots_of_bearing", "chasm_stone", "consecrated_wraps", "crellas_crozier", "crown", "cyclone", "dagon", "dagon_2", "dagon_3", "dagon_4", "dagon_5", "devastator", "diadem", "disperser", "essence_distiller", "falcon_blade", "force_staff", "guardian_greaves", "gungir", "harpoon", "helm_of_the_overlord", "holy_locket", "hydras_breath", "infused_raindrop", "kaya", "kaya_and_sange", "mage_slayer", "meteor_hammer", "necronomicon_1", "necronomicon_2", "necronomicon_3", "nullifier", "orb_of_corrosion", "orb_of_frost", "orchid", "overwhelming_blink", "pavise", "phylactery", "refresher", "revenants_brooch", "rod_of_atos", "shawl", "sheepstick", "specialists_array", "splintmail", "swift_blink", "ultimate_scepter", "ultimate_scepter_2", "veil_of_discord", "voodoo_mask", "wind_waker", "witch_blade", "wizard_hat", "yasha_and_kaya"] },
    Shop { name: "Ancient Weaponry", tag: 1, x_milli: 49500, y_milli: 263500, items: &["abyssal_blade", "armlet", "bfury", "butterfly", "cranium_basher", "ethereal_blade", "greater_crit", "invis_sword", "lesser_crit", "monkey_king_bar", "radiance", "rapier"] },
    Shop { name: "Supportive Vestments", tag: 1, x_milli: 57500, y_milli: 262500, items: &["ancient_janggo", "arcane_boots", "buckler", "headdress", "medallion_of_courage", "mekansm", "pipe", "ring_of_aquila", "ring_of_basilius", "tranquil_boots", "urn_of_shadows", "vladmir"] },
    Shop { name: "Enchanted Artifacts", tag: 1, x_milli: 51500, y_milli: 262500, items: &["desolator", "diffusal_blade", "diffusal_blade_2", "heavens_halberd", "helm_of_the_dominator", "maelstrom", "mask_of_madness", "mjollnir", "sange", "sange_and_yasha", "satanic", "skadi", "yasha"] },
    Shop { name: "Gateway Relics", tag: 1, x_milli: 59656, y_milli: 263500, items: &["bracer", "hand_of_midas", "magic_wand", "null_talisman", "oblivion_staff", "pers", "phase_boots", "poor_mans_shield", "power_treads", "soul_ring", "travel_boots", "travel_boots_2", "wraith_band"] },
    Shop { name: "Protectorate", tag: 1, x_milli: 53500, y_milli: 262500, items: &["assault", "black_king_bar", "blade_mail", "bloodstone", "crimson_guard", "heart", "hood_of_defiance", "manta", "shivas_guard", "soul_booster", "sphere", "vanguard"] },
    Shop { name: "Trophy Dealer", tag: 1, x_milli: 260781, y_milli: 74688, items: &["blight_stone", "spirit_vessel", "tome_of_knowledge", "wind_lace"] },
    Shop { name: "Black Market", tag: 1, x_milli: 264563, y_milli: 75500, items: &["bloodthorn", "dragon_lance", "echo_sabre", "faerie_fire", "glimmer_cape", "hurricane_pike", "lotus_orb", "moon_shard", "octarine_core", "silver_edge", "solar_crest"] },
    Shop { name: "Demonic Artifacts", tag: 1, x_milli: 269500, y_milli: 69500, items: &["blink", "boots", "cloak", "gem", "ghost", "gloves", "lifesteal", "ring_of_health", "ring_of_regen", "shadow_amulet", "sobi_mask", "void_stone"] },
    Shop { name: "Weapons Dealer", tag: 1, x_milli: 261500, y_milli: 63500, items: &["blades_of_attack", "broadsword", "chainmail", "claymore", "helm_of_iron_will", "javelin", "mithril_hammer", "orb_of_venom", "quarterstaff", "quelling_blade", "ring_of_protection", "stout_shield", "stout_shield_ranged"] },
    Shop { name: "Sena The Accessorizer", tag: 1, x_milli: 264500, y_milli: 63500, items: &["belt_of_strength", "blade_of_alacrity", "boots_of_elves", "branches", "circlet", "gauntlets", "magic_stick", "mantle", "ogre_axe", "robe", "slippers", "staff_of_wizardry"] },
    Shop { name: "Tomb of Relics", tag: 1, x_milli: 268625, y_milli: 74500, items: &["bottle", "clarity", "courier", "dust", "enchanted_mango", "flask", "flying_courier", "smoke_of_deceit", "tango", "tpscroll", "ward_observer", "ward_sentry"] },
    Shop { name: "Arcane Sanctum", tag: 1, x_milli: 255500, y_milli: 66500, items: &["aeon_disk", "aether_lens", "aghanims_shard", "angels_demise", "arcane_blink", "basher", "blitz_knuckles", "blood_grenade", "boots_of_bearing", "chasm_stone", "consecrated_wraps", "crellas_crozier", "crown", "cyclone", "dagon", "dagon_2", "dagon_3", "dagon_4", "dagon_5", "devastator", "diadem", "disperser", "essence_distiller", "falcon_blade", "force_staff", "guardian_greaves", "gungir", "harpoon", "helm_of_the_overlord", "holy_locket", "hydras_breath", "infused_raindrop", "kaya", "kaya_and_sange", "mage_slayer", "meteor_hammer", "necronomicon_1", "necronomicon_2", "necronomicon_3", "nullifier", "orb_of_corrosion", "orb_of_frost", "orchid", "overwhelming_blink", "pavise", "phylactery", "refresher", "revenants_brooch", "rod_of_atos", "shawl", "sheepstick", "specialists_array", "splintmail", "swift_blink", "ultimate_scepter", "ultimate_scepter_2", "veil_of_discord", "voodoo_mask", "wind_waker", "witch_blade", "wizard_hat", "yasha_and_kaya"] },
    Shop { name: "Ancient Weaponry", tag: 1, x_milli: 258500, y_milli: 62500, items: &["abyssal_blade", "armlet", "bfury", "butterfly", "cranium_basher", "ethereal_blade", "greater_crit", "invis_sword", "lesser_crit", "monkey_king_bar", "radiance", "rapier"] },
    Shop { name: "Supportive Vestments", tag: 1, x_milli: 255500, y_milli: 68500, items: &["ancient_janggo", "arcane_boots", "buckler", "headdress", "medallion_of_courage", "mekansm", "pipe", "ring_of_aquila", "ring_of_basilius", "tranquil_boots", "urn_of_shadows", "vladmir"] },
    Shop { name: "Enchanted Artifacts", tag: 1, x_milli: 256500, y_milli: 62500, items: &["desolator", "diffusal_blade", "diffusal_blade_2", "heavens_halberd", "helm_of_the_dominator", "maelstrom", "mask_of_madness", "mjollnir", "sange", "sange_and_yasha", "satanic", "skadi", "yasha"] },
    Shop { name: "Gateway Relics", tag: 1, x_milli: 256500, y_milli: 70500, items: &["bracer", "hand_of_midas", "magic_wand", "null_talisman", "oblivion_staff", "pers", "phase_boots", "poor_mans_shield", "power_treads", "soul_ring", "travel_boots", "travel_boots_2", "wraith_band"] },
    Shop { name: "Protectorate", tag: 1, x_milli: 255500, y_milli: 64500, items: &["assault", "black_king_bar", "blade_mail", "bloodstone", "crimson_guard", "heart", "hood_of_defiance", "manta", "shivas_guard", "soul_booster", "sphere", "vanguard"] },
    Shop { name: "Goblin Laboratory", tag: 2, x_milli: 278000, y_milli: 232000, items: &["boots", "energy_booster", "helm_of_iron_will", "lifesteal", "magic_stick", "orb_of_venom", "ring_of_health", "ring_of_regen", "sobi_mask", "stout_shield", "stout_shield_ranged", "tpscroll", "void_stone"] },
    Shop { name: "Goblin Laboratory", tag: 2, x_milli: 49000, y_milli: 97000, items: &["boots", "energy_booster", "helm_of_iron_will", "lifesteal", "magic_stick", "orb_of_venom", "ring_of_health", "ring_of_regen", "sobi_mask", "stout_shield", "stout_shield_ranged", "tpscroll", "void_stone"] },
    Shop { name: "Goblin Merchant", tag: 2, x_milli: 49000, y_milli: 94000, items: &["belt_of_strength", "blades_of_attack", "blink", "blitz_knuckles", "blood_grenade", "boots_of_elves", "broadsword", "chainmail", "chasm_stone", "crown", "diadem", "gloves", "infused_raindrop", "quarterstaff", "quelling_blade", "robe", "shawl", "slippers", "splintmail", "ultimate_orb", "voodoo_mask"] },
    Shop { name: "Goblin Merchant", tag: 2, x_milli: 278000, y_milli: 229000, items: &["belt_of_strength", "blades_of_attack", "blink", "blitz_knuckles", "blood_grenade", "boots_of_elves", "broadsword", "chainmail", "chasm_stone", "crown", "diadem", "gloves", "infused_raindrop", "quarterstaff", "quelling_blade", "robe", "shawl", "slippers", "splintmail", "ultimate_orb", "voodoo_mask"] },
    Shop { name: "Furbolg's hut", tag: 2, x_milli: 47797, y_milli: 94953, items: &["blight_stone", "cloak", "mantle", "wind_lace"] },
    Shop { name: "Furbolg's hut", tag: 2, x_milli: 279234, y_milli: 230016, items: &["blight_stone", "cloak", "mantle", "wind_lace"] },
    Shop { name: "Leragas The Vile", tag: 4, x_milli: 213000, y_milli: 164000, items: &["demon_edge", "eagle", "energy_booster", "fluffy_hat", "hyperstone", "mystic_staff", "platemail", "point_booster", "reaver", "relic", "ring_of_tarrasque", "talisman_of_evasion", "tiara_of_selemene", "ultimate_orb", "vitality_booster"] },
    Shop { name: "Leragas The Vile", tag: 4, x_milli: 92000, y_milli: 145000, items: &["demon_edge", "eagle", "energy_booster", "fluffy_hat", "hyperstone", "mystic_staff", "platemail", "point_booster", "reaver", "relic", "ring_of_tarrasque", "talisman_of_evasion", "tiara_of_selemene", "ultimate_orb", "vitality_booster"] },
];

pub fn reach_milli(tag: u8) -> Option<i32> {
    match tag {
        1 => Some(20312),
        2 => Some(9766),
        4 => Some(10937),
        _ => None,
    }
}

pub fn tag_name(tag: u8) -> &'static str {
    match tag {
        1 => "home",
        2 => "side",
        4 => "secret",
        _ => "",
    }
}

pub fn listed(item: &str) -> bool {
    SHOPS.iter().any(|shop| shop.items.contains(&item))
}

pub fn sellers(item: &str) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    for shop in SHOPS.iter().filter(|shop| shop.items.contains(&item)) {
        if !names.contains(&shop.name) {
            names.push(shop.name);
        }
    }
    names
}

fn position(shop: &Shop) -> (i64, i64) {
    (milli(i64::from(shop.x_milli)), milli(i64::from(shop.y_milli)))
}

fn squared_distance(shop: &Shop, x: i64, y: i64) -> i64 {
    let (sx, sy) = position(shop);
    let (dx, dy) = (x - sx, y - sy);
    dx * dx + dy * dy
}

pub fn nearest_in_radius(x: i64, y: i64, radius: i64) -> Option<&'static Shop> {
    SHOPS.iter().filter(|shop| squared_distance(shop, x, y) <= radius * radius).min_by_key(|shop| squared_distance(shop, x, y))
}

pub fn hero_reach(g: &Game, shop: &Shop, unit: usize) -> bool {
    let (x, y) = position(shop);
    reach_milli(shop.tag).is_some_and(|reach| g.within(unit, x, y, i64::from(reach)))
}

pub fn at_any(g: &Game, unit: usize) -> bool {
    SHOPS.iter().any(|shop| hero_reach(g, shop, unit))
}

pub fn reachable_items(g: &Game, unit: usize) -> BTreeSet<&'static str> {
    SHOPS.iter().filter(|shop| hero_reach(g, shop, unit)).flat_map(|shop| shop.items.iter().copied()).collect()
}

pub fn nearest_seller(g: &Game, unit: usize, item: &str) -> Option<&'static Shop> {
    let (x, y) = g.position(unit);
    SHOPS.iter().filter(|shop| shop.items.contains(&item)).min_by_key(|shop| squared_distance(shop, x, y))
}

pub fn place(shop: &Shop) -> (i64, i64) {
    position(shop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_shop_is_found_only_inside_the_radius() {
        let (x, y) = position(&SHOPS[0]);
        assert_eq!(nearest_in_radius(x, y, 0).map(|shop| shop.name), Some(SHOPS[0].name));
        assert!(nearest_in_radius(0, 0, milli(1000)).is_none());
    }

    #[test]
    fn a_listed_item_names_each_of_its_sellers_once() {
        let item = SHOPS[0].items[0];
        assert!(listed(item));
        let names = sellers(item);
        assert_eq!(names.iter().filter(|name| **name == SHOPS[0].name).count(), 1);
        assert!(!listed("no_such_item") && sellers("no_such_item").is_empty());
    }
}
