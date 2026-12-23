use jayzee_engine::inventory::{item_bonus, ITEM_STATS};

use super::item_speed_tests::{seated, wear};
use super::rules::Pack;

const LANCE_REACH: &str = "attack_range";
const STATS_OF_688G: [(&str, &[(&str, i32)]); 46] = [
    ("abyssal_blade", &[("damage", 85), ("strength", 10), ("bash_chance", 25), ("bash_duration", 22), ("bash_damage", 60), ("bash_chance_ranged", 10), ("bash_cooldown", 37)]),
    ("arcane_boots", &[("mana", 250), ("move_speed", 54)]),
    ("assault", &[("armor", 1000), ("attack_speed", 35)]),
    ("blade_mail", &[("armor", 600), ("damage", 22), ("intelligence", 10)]),
    ("bloodstone", &[("health", 500), ("mana", 400), ("mana_regen_amp", 200), ("health_regen", 900)]),
    ("bloodthorn", &[("damage", 68), ("intelligence", 25), ("attack_speed", 30), ("mana_regen_amp", 150), ("crit_chance", 20), ("crit_multiplier", 175)]),
    ("cyclone", &[("intelligence", 10), ("move_speed", 39), ("mana_regen_amp", 150)]),
    ("dagon", &[("strength", 3), ("agility", 3), ("intelligence", 16), ("damage", 9)]),
    ("dagon_2", &[("strength", 3), ("agility", 3), ("intelligence", 19), ("damage", 9)]),
    ("dagon_3", &[("strength", 3), ("agility", 3), ("intelligence", 22), ("damage", 9)]),
    ("dagon_4", &[("strength", 3), ("agility", 3), ("intelligence", 25), ("damage", 9)]),
    ("dagon_5", &[("strength", 3), ("agility", 3), ("intelligence", 28), ("damage", 9)]),
    ("desolator", &[("damage", 50)]),
    ("dragon_lance", &[("strength", 12), ("agility", 14)]),
    ("flask", &[]),
    ("force_staff", &[("intelligence", 10), ("health_regen", 400)]),
    ("guardian_greaves", &[("armor", 500), ("mana", 250), ("move_speed", 54), ("strength", 5), ("agility", 5), ("intelligence", 5)]),
    ("heavens_halberd", &[("evasion", 25), ("strength", 20), ("damage", 25)]),
    ("helm_of_the_dominator", &[("armor", 500), ("health_regen", 300), ("damage", 20), ("lifesteal", 15)]),
    ("hurricane_pike", &[("strength", 15), ("agility", 20), ("intelligence", 10), ("health_regen", 400)]),
    ("invis_sword", &[("damage", 22), ("attack_speed", 30)]),
    ("mask_of_madness", &[("lifesteal", 20)]),
    ("moon_shard", &[("attack_speed", 120), ("night_vision", 3906)]),
    ("null_talisman", &[("strength", 3), ("agility", 3), ("intelligence", 6), ("damage", 3)]),
    ("octarine_core", &[("health", 450), ("mana", 400), ("mana_regen_amp", 100), ("cooldown_reduction", 25), ("intelligence", 25), ("health_regen", 400)]),
    ("phase_boots", &[("damage", 24), ("move_speed", 49)]),
    ("power_treads", &[("attack_speed", 25), ("move_speed", 49), ("agility", 9)]),
    ("power_treads_intelligence", &[("attack_speed", 25), ("move_speed", 49), ("intelligence", 9)]),
    ("power_treads_strength", &[("attack_speed", 25), ("move_speed", 49), ("strength", 9)]),
    ("ring_of_basilius", &[("armor", 100), ("damage", 6)]),
    ("ring_of_basilius_normal", &[("armor", 100), ("damage", 6)]),
    ("sange", &[("strength", 16), ("damage", 10)]),
    ("sange_and_yasha", &[("strength", 16), ("agility", 16), ("attack_speed", 16), ("speed_pct", 16), ("damage", 16)]),
    ("satanic", &[("damage", 20), ("strength", 25), ("armor", 500), ("health_regen", 300), ("lifesteal", 25)]),
    ("shivas_guard", &[("armor", 1500), ("intelligence", 30)]),
    ("smoke_of_deceit", &[]),
    ("solar_crest", &[("armor", 1000), ("mana_regen_amp", 75), ("evasion", 25)]),
    ("soul_ring", &[("health_regen", 300), ("mana_regen_amp", 50)]),
    ("spirit_vessel", &[("strength", 6), ("mana_regen_amp", 75), ("health", 250)]),
    ("tranquil_boots", &[("move_speed", 83), ("health_regen", 1200), ("armor", 300)]),
    ("tranquil_boots_broken", &[("move_speed", 59), ("armor", 300)]),
    ("travel_boots", &[("move_speed", 98)]),
    ("travel_boots_2", &[("move_speed", 98)]),
    ("urn_of_shadows", &[("strength", 6), ("mana_regen_amp", 50)]),
    ("veil_of_discord", &[("intelligence", 6), ("armor", 600), ("health_regen", 600), ("strength", 6), ("agility", 6), ("damage", 6)]),
    ("vladmir", &[("strength", 2), ("agility", 2), ("intelligence", 2)]),
];

#[test]
fn an_item_gives_the_stats_of_688g_and_no_others() {
    for pack in [Pack::Moba, Pack::Bota] {
        for (name, wanted) in STATS_OF_688G {
            let mut f = seated(pack);
            wear(&mut f, 0, name);
            for stat in ITEM_STATS.into_iter().filter(|&stat| stat != LANCE_REACH) {
                let value = wanted.iter().find(|(named, _)| *named == stat).map_or(0, |&(_, value)| value);
                assert_eq!(item_bonus(&f.w, f.caster, stat), value, "{stat} of {name}");
            }
        }
    }
}
