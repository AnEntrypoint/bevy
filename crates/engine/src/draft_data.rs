use super::data::reader::Catalog;

const BOTA_ONLY_HERO: &str = "neckbeard";

pub struct Roster {
    pub heroes: &'static [&'static str],
    pub groups: &'static str,
    pub sentinel_last: usize,
    pub techies: Option<usize>,
}

pub static MOBA_ROSTER: Roster = Roster {
    heroes: &HEROES,
    groups: "2332312122323113233321332223111212211312312311323111321311322111213222213133112211212333231133333223333321313212",
    sentinel_last: 59,
    techies: Some(22),
};

pub static BOTA_ROSTER: Roster = Roster { heroes: &BOTA_HEROES, groups: "111111111111111111111111", sentinel_last: 11, techies: None };

impl Roster {
    pub fn of(cat: &Catalog) -> &'static Roster {
        if cat.unit_index(BOTA_ONLY_HERO).is_some() { &BOTA_ROSTER } else { &MOBA_ROSTER }
    }

    pub fn drafted(&self) -> &'static [&'static str] {
        &self.heroes[..self.groups.len()]
    }

    pub fn group_of(&self, index: usize) -> Option<u8> {
        self.groups.as_bytes().get(index).map(|digit| digit - b'0')
    }

    pub fn group(&self, group: u8) -> Vec<&'static str> {
        self.heroes.iter().enumerate().filter(|&(index, _)| self.group_of(index) == Some(group)).map(|(_, &hero)| hero).collect()
    }

    pub fn barred_from_random(&self) -> Option<&'static str> {
        self.techies.and_then(|index| self.heroes.get(index)).copied()
    }

    pub fn find_drafted(&self, hero: &str) -> Option<&'static str> {
        self.drafted().iter().copied().find(|&known| known == hero)
    }
}

pub const BOTA_HEROES: [&str; 24] = [
    "neckbeard",
    "wojak",
    "bloomer",
    "tradwife",
    "boomer",
    "coomer",
    "gondola",
    "spurdo",
    "howard",
    "sanic",
    "lankdad",
    "finger_dan",
    "willie",
    "noscope",
    "dino",
    "ecce",
    "bot_bernard",
    "shoop",
    "npc",
    "forever",
    "cole",
    "grey",
    "ghillie",
    "gothgirl",
];

pub const HEROES: [&str; 127] = [
    "vengefulspirit",
    "zuus",
    "enchantress",
    "morphling",
    "crystal_maiden",
    "sven",
    "naga_siren",
    "earthshaker",
    "riki",
    "lone_druid",
    "lina",
    "juggernaut",
    "silencer",
    "treant",
    "elder_titan",
    "keeper_of_the_light",
    "ursa",
    "ogre_magi",
    "tinker",
    "furion",
    "phantom_lancer",
    "tiny",
    "techies",
    "chen",
    "luna",
    "sniper",
    "troll_warlord",
    "shadow_shaman",
    "wisp",
    "brewmaster",
    "centaur",
    "bounty_hunter",
    "dragon_knight",
    "antimage",
    "drow_ranger",
    "omniknight",
    "beastmaster",
    "jakiro",
    "alchemist",
    "mirana",
    "storm_spirit",
    "huskar",
    "templar_assassin",
    "puck",
    "rattletrap",
    "kunkka",
    "windrunner",
    "gyrocopter",
    "disruptor",
    "tusk",
    "phoenix",
    "bristleback",
    "rubick",
    "ember_spirit",
    "legion_commander",
    "skywrath_mage",
    "shredder",
    "earth_spirit",
    "oracle",
    "phantom_assassin",
    "medusa",
    "night_stalker",
    "skeleton_king",
    "doom_bringer",
    "nyx_assassin",
    "slardar",
    "queenofpain",
    "clinkz",
    "faceless_void",
    "viper",
    "razor",
    "life_stealer",
    "pugna",
    "tidehunter",
    "bane",
    "necrolyte",
    "pudge",
    "spirit_breaker",
    "weaver",
    "nevermore",
    "sand_king",
    "axe",
    "bloodseeker",
    "abaddon",
    "spectre",
    "witch_doctor",
    "obsidian_destroyer",
    "warlock",
    "meepo",
    "dazzle",
    "abyssal_underlord",
    "undying",
    "dark_seer",
    "invoker",
    "enigma",
    "batrider",
    "ancient_apparition",
    "slark",
    "terrorblade",
    "leshrac",
    "shadow_demon",
    "lich",
    "death_prophet",
    "lion",
    "venomancer",
    "magnataur",
    "visage",
    "chaos_knight",
    "winter_wyvern",
    "arc_warden",
    "lycan",
    "broodmother",
    "monkey_king",
    "pangolier",
    "dark_willow",
    "grimstroke",
    "mars",
    "void_spirit",
    "snapfire",
    "hoodwink",
    "dawnbreaker",
    "marci",
    "primal_beast",
    "muerta",
    "ringmaster",
    "kez",
    "largo",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::reader::parse;

    const MOBA: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const BOTA: &[u8] = include_bytes!("../../../testdata/bota/bota.osdt");

    #[test]
    fn each_pack_drafts_heroes_its_own_catalogue_holds() {
        for (image, count, drafted) in [(MOBA, 127, 112), (BOTA, 24, 24)] {
            let (cat, _) = parse(image).expect("the image parses");
            let roster = Roster::of(&cat);
            assert_eq!(roster.heroes.len(), count);
            assert_eq!(roster.drafted().len(), drafted, "one group digit per hero of the draft modes");
            assert!(roster.sentinel_last < drafted);
            for hero in roster.heroes {
                assert!(cat.unit_index(hero).is_some(), "{hero} is not a unit of its pack");
            }
        }
    }

    #[test]
    fn every_playable_hero_of_the_moba_pack_is_offered_and_has_a_rigged_model() {
        let (cat, _) = parse(MOBA).expect("the image parses");
        assert_eq!(MOBA_ROSTER.heroes.iter().collect::<std::collections::BTreeSet<_>>().len(), HEROES.len(), "no hero is listed twice");
        for hero in HEROES {
            let unit = cat.unit_index(hero).expect("a unit of the pack");
            assert!(cat.unit_ext[unit].player_controlled, "{hero} is not a hero");
            assert!(cat.name(cat.units[unit].model).ends_with("-skinned"), "{hero} has no rigged model");
        }
        for (at, unit) in cat.units.iter().enumerate() {
            let name = cat.name(unit.name);
            if cat.unit_ext[at].player_controlled && !name.ends_with("_form") && !cat.name(unit.model).is_empty() {
                assert!(HEROES.contains(&name), "{name} cannot be picked");
            }
        }
    }

    #[test]
    fn the_draft_modes_deal_only_the_heroes_of_oscrafts_draft_list() {
        assert_eq!(MOBA_ROSTER.drafted().last(), Some(&"broodmother"));
        assert_eq!((MOBA_ROSTER.find_drafted("lycan"), MOBA_ROSTER.find_drafted("mars")), (Some("lycan"), None));
        assert_eq!(BOTA_ROSTER.drafted(), BOTA_ROSTER.heroes);
    }

    #[test]
    fn only_the_moba_roster_bars_techies_and_bota_has_one_group() {
        assert_eq!(MOBA_ROSTER.barred_from_random(), Some("techies"));
        assert_eq!(BOTA_ROSTER.barred_from_random(), None);
        assert_eq!(BOTA_ROSTER.group(1).len(), BOTA_HEROES.len());
        assert!(BOTA_ROSTER.group(2).is_empty() && BOTA_ROSTER.group(3).is_empty());
    }
}
