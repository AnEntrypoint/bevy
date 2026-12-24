use jayzee_engine::data::types::Item;
use jayzee_engine::inventory::ITEM_STATS;

pub(crate) const NAMES: [(&str, &str); 123] = [
    ("abyssal_blade", "Abyssal Blade"),
    ("aegis", "Aegis of the Immortal"),
    ("aghanims_shard", "Aghanim's Shard"),
    ("aghanims_shard_roshan", "Aghanim's Shard"),
    ("ancient_janggo", "Ancient Janggo"),
    ("ancient_janggo_empty", "Ancient Janggo (empty)"),
    ("angels_demise", "Angel's Demise"),
    ("armlet", "Armlet of Mordiggian"),
    ("armlet_courier", "Armlet of Mordiggian"),
    ("armlet_on", "Armlet of Mordiggian"),
    ("basher", "Skull Basher"),
    ("belt_of_strength", "Belt of Giant Strength"),
    ("bfury", "Battle Fury"),
    ("black_king_bar_5", "Black King Bar (5)"),
    ("black_king_bar_6", "Black King Bar (6)"),
    ("black_king_bar_7", "Black King Bar (7)"),
    ("black_king_bar_8", "Black King Bar (8)"),
    ("black_king_bar_9", "Black King Bar (9)"),
    ("blink", "Kelen's Dagger"),
    ("boots", "Boots of Speed"),
    ("boots_of_elves", "Boots of Elvenskin"),
    ("bottle", "Magical Bottle"),
    ("bottle_bounty", "Bottle (Bounty)"),
    ("bottle_bounty_loan", "Bottle (Bounty)"),
    ("bottle_double_damage", "Bottle (Double Damage)"),
    ("bottle_double_damage_loan", "Bottle (Double Damage)"),
    ("bottle_empty", "Empty Bottle"),
    ("bottle_empty_loan", "Empty Bottle"),
    ("bottle_haste", "Bottle (Haste)"),
    ("bottle_haste_loan", "Bottle (Haste)"),
    ("bottle_illusion", "Bottle (Illusion)"),
    ("bottle_illusion_loan", "Bottle (Illusion)"),
    ("bottle_invisibility", "Bottle (Invisibility)"),
    ("bottle_invisibility_loan", "Bottle (Invisibility)"),
    ("bottle_loan", "Magical Bottle"),
    ("bottle_regeneration", "Bottle (Regeneration)"),
    ("bottle_regeneration_loan", "Bottle (Regeneration)"),
    ("branches", "Ironwood Branch"),
    ("buckler", "Nathrezim Buckler"),
    ("butterfly", "The Butterfly"),
    ("circlet", "Circlet of Nobility"),
    ("clarity", "Clarity Potion"),
    ("cloak", "Planeswalker's Cloak"),
    ("courier", "Animal Courier"),
    ("crellas_crozier", "Crella's Crozier"),
    ("cyclone", "Eul's Scepter"),
    ("dagon_2", "Dagon Level 2"),
    ("dagon_3", "Dagon Level 3"),
    ("dagon_4", "Dagon Level 4"),
    ("dagon_5", "Dagon Level 5"),
    ("desolator", "Stygian Desolator"),
    ("diffusal_blade_2", "Diffusal Blade Level 2"),
    ("diffusal_blade_2_empty", "Diffusal Blade Level 2"),
    ("diffusal_blade_empty", "Diffusal Blade"),
    ("dust", "Dust of Appearance"),
    ("eagle", "Eaglehorn"),
    ("flask", "Healing Salve"),
    ("gauntlets", "Gauntlets of Strength"),
    ("gem", "Gem of True Sight"),
    ("gem_courier", "Gem of True Sight"),
    ("ghost", "Ghost Scepter"),
    ("gloves", "Gloves of Haste"),
    ("greater_crit", "Buriza-do Kyanon"),
    ("gungir", "Gleipnir"),
    ("headdress", "Headdress"),
    ("heart", "Heart of Tarrasque"),
    ("heart_disabled", "Heart of Tarrasque"),
    ("heavens_halberd", "Heaven's Halberd"),
    ("hydras_breath", "Hydra's Breath"),
    ("invis_sword", "Lothar's Edge"),
    ("lesser_crit", "Crystalys"),
    ("lifesteal", "Mask of Death"),
    ("manta", "Manta Style"),
    ("manta_ranged", "Manta Style"),
    ("mantle", "Mantle of Intelligence"),
    ("monkey_king_bar_inactive", "Monkey King Bar (off)"),
    ("necronomicon_1", "Necronomicon Level 1"),
    ("necronomicon_2", "Necronomicon Level 2"),
    ("necronomicon_3", "Necronomicon Level 3"),
    ("orb_of_venom_ranged", "Orb of Venom"),
    ("orchid", "Orchid Malevolence"),
    ("pers", "Perseverance"),
    ("pipe", "Pipe of Insight"),
    ("platemail", "Plate Mail"),
    ("poor_mans_shield", "Poor Man's Shield"),
    ("poor_mans_shield_ranged", "Poor Man's Shield"),
    ("power_treads_intelligence", "Treads (Intelligence)"),
    ("power_treads_strength", "Treads (Strength)"),
    ("quelling_blade_ranged", "Quelling Blade"),
    ("radiance_off", "Radiance (off)"),
    ("rapier", "Divine Rapier"),
    ("rapier_undroppable", "Divine Rapier"),
    ("reaver", "Messerschmidt's Reaver"),
    ("refresher", "Refresher Orb"),
    ("relic", "Sacred Relic"),
    ("revenants_brooch", "Revenant's Brooch"),
    ("ring_of_aquila_normal", "Ring of Aquila"),
    ("ring_of_basilius_normal", "Ring of Basilius"),
    ("ring_of_regen", "Ring of Regeneration"),
    ("robe", "Robe of the Magi"),
    ("sheepstick", "Scythe of Vyse"),
    ("shivas_guard", "Shiva's Guard"),
    ("skadi", "Eye of Skadi"),
    ("skadi_ranged", "Eye of Skadi"),
    ("slippers", "Slippers of Agility"),
    ("specialists_array", "Specialist's Array"),
    ("sphere", "Linken's Sphere"),
    ("sphere_recharging", "Linken's Sphere"),
    ("stout_shield_ranged", "Stout Shield"),
    ("tango", "Ancient Tango"),
    ("tango_single", "Borrowed Tango"),
    ("tpscroll", "Scroll of Town Portal"),
    ("tranquil_boots_broken", "Tranquil Boots"),
    ("travel_boots", "Boots of Travel"),
    ("travel_boots_2", "Boots of Travel II"),
    ("ultimate_scepter", "Aghanim's Scepter"),
    ("ultimate_scepter_2", "Aghanim's Blessing"),
    ("ultimate_scepter_alchemist", "Aghanim's Scepter"),
    ("ultimate_scepter_roshan", "Aghanim's Blessing"),
    ("vanguard_ranged", "Vanguard"),
    ("vladmir", "Vladmir's Offering"),
    ("ward_observer", "Observer Wards"),
    ("ward_sentry", "Sentry Wards"),
];

const SMALL_WORDS: [&str; 4] = ["and", "in", "of", "the"];

pub fn title(name: &str) -> String {
    let bare = name.strip_prefix("item_").unwrap_or(name);
    NAMES.binary_search_by_key(&bare, |row| row.0).map_or_else(|_| capitalised(bare), |at| NAMES[at].1.to_owned())
}

fn capitalised(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for word in name.split('_').filter(|word| !word.is_empty()) {
        let first = out.is_empty();
        if !first {
            out.push(' ');
        }
        if !first && SMALL_WORDS.contains(&word) {
            out.push_str(word);
            continue;
        }
        let mut letters = word.chars();
        out.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(letters.as_str());
    }
    out
}

fn hundredths(n: i32) -> String {
    let sign = if n < 0 { '-' } else { '+' };
    let text = format!("{sign}{}.{:02}", n.abs() / 100, n.abs() % 100);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn seconds(ticks: i32) -> String {
    let tenths = (ticks * 10 + 8) / 16;
    if tenths % 10 == 0 { (tenths / 10).to_string() } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

fn map_units(milli_cells: i32) -> i32 {
    (milli_cells * 64 + 500) / 1000
}

fn speed_units(milli_cells_a_tick: i32) -> i32 {
    (milli_cells_a_tick * 1024 + 500).div_euclid(1000)
}

fn stat_of(def: &Item, stat: &str) -> i32 {
    ITEM_STATS.iter().position(|name| *name == stat).map_or(0, |at| def.stats[at])
}

fn words_of_stat(def: &Item, stat: &str, n: i32) -> Option<String> {
    let other = |name: &str| stat_of(def, name);
    Some(match stat {
        "armor" => format!("{} armor", hundredths(n)),
        "health_regen" => format!("{} health per second", hundredths(n)),
        "mana_regen" => format!("{} mana per second", hundredths(n)),
        "damage" | "health" | "mana" | "strength" | "agility" | "intelligence" => format!("{n:+} {stat}"),
        "move_speed" => format!("{:+} movement speed", speed_units(n)),
        "speed_pct" => format!("{n:+}% movement speed"),
        "attack_speed" => format!("{n:+}% attack speed"),
        "magic_resist" => format!("{n:+}% magic resistance"),
        "evasion" => format!("{n:+}% evasion"),
        "spell_amp" => format!("{n:+}% spell damage"),
        "lifesteal" => format!("{n:+}% lifesteal"),
        "spell_lifesteal" => format!("{n:+}% spell lifesteal"),
        "status_resist" => format!("{n:+}% status resistance"),
        "slow_resist" => format!("{n:+}% slow resistance"),
        "hp_regen_amp" => format!("{n:+}% health regeneration"),
        "mana_regen_amp" => format!("{n:+}% mana regeneration"),
        "mana_cost_reduction" => format!("-{n}% mana costs"),
        "cooldown_reduction" => format!("-{n}% cooldowns"),
        "cast_range" => format!("{:+} cast range", map_units(n)),
        "attack_range" => format!("{:+} attack range", map_units(n)),
        "night_vision" => format!("{:+} night vision", map_units(n)),
        "true_sight" => format!("true sight within {}", map_units(n)),
        "gold_per_min" => format!("{n:+} gold per minute"),
        "xp_per_min" => format!("{n:+} experience per minute"),
        "creep_damage_pct" => format!("{n:+}% damage to creeps"),
        "crit_chance" => format!("{n}% chance to strike for {}% damage", other("crit_multiplier")),
        "cleave" => format!("{n}% cleave"),
        "bash_chance" => format!("{n}% chance to stun for {} s", seconds(other("bash_duration"))),
        "block_chance" => format!("{n}% chance to block {} damage", other("block_amount")),
        "spell_block" => "blocks a spell".to_owned(),
        "true_strike" => "attacks never miss".to_owned(),
        "scepter" => "improves the ultimate".to_owned(),
        "shard" => "improves an ability".to_owned(),
        _ => return None,
    })
}

pub fn stat_words(def: &Item) -> Vec<String> {
    ITEM_STATS.iter().zip(def.stats).filter(|row| row.1 != 0).filter_map(|(stat, n)| words_of_stat(def, stat, n)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::item_speed_tests::seated;
    use super::super::rules::Pack;
    use super::super::shops;
    use super::*;

    const LONGEST_NAME: usize = 22;

    #[test]
    fn the_names_stand_in_order_so_each_is_found() {
        assert!(NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(["wind_lace", "item_cyclone", "ancient_janggo", "helm_of_the_dominator"].map(title), ["Wind Lace", "Eul's Scepter", "Ancient Janggo", "Helm of the Dominator"]);
    }

    #[test]
    fn every_item_has_a_name_that_fits_its_card_and_its_stats_are_words() {
        for pack in [Pack::Moba, Pack::Bota] {
            let f = seated(pack);
            assert!(NAMES.iter().all(|row| f.w.cat.item_index(row.0).is_some()), "every named item is in the catalogue");
            for def in &f.w.cat.items {
                let id = f.w.cat.name(def.name);
                assert!(!title(id).contains('_'), "{id}");
                assert!(!shops::listed(id) || title(id).len() <= LONGEST_NAME, "{} is too long", title(id));
                assert!(stat_words(def).iter().all(|text| !text.contains('_')), "{id}: {:?}", stat_words(def));
            }
        }
    }

    #[test]
    fn stats_are_told_in_the_units_a_player_knows() {
        let f = seated(Pack::Moba);
        let told = |name: &str| stat_words(&f.w.cat.items[f.w.cat.item_index(name).expect("an item")]).join(", ");
        assert_eq!(told("wind_lace"), "+20 movement speed");
        assert_eq!(told("boots"), "+50 movement speed");
        assert_eq!(told("aether_lens"), "+300 mana, +250 cast range, +100% mana regeneration");
        assert_eq!(told("satanic"), "+5 armor, +20 damage, +25 strength, +3 health per second, +25% lifesteal");
        assert_eq!(told("greater_crit"), "+81 damage, 25% chance to strike for 240% damage");
    }
}
