use super::forms;
use super::rules::Pack;

const HERO_SCALE: &[(&str, i64)] = &[
    ("abyssal_underlord", 95),
    ("ancient_apparition", 117),
    ("bane", 150),
    ("batrider", 120),
    ("bloodseeker", 125),
    ("bounty_hunter", 120),
    ("bristleback", 165),
    ("centaur", 175),
    ("dark_seer", 115),
    ("dazzle", 120),
    ("disruptor", 110),
    ("doom_bringer", 110),
    ("dragon_knight", 135),
    ("earthshaker", 110),
    ("enigma", 150),
    ("faceless_void", 130),
    ("gyrocopter", 110),
    ("huskar", 115),
    ("invoker", 125),
    ("keeper_of_the_light", 120),
    ("kunkka", 110),
    ("legion_commander", 130),
    ("life_stealer", 150),
    ("meepo", 140),
    ("necrolyte", 130),
    ("nevermore", 115),
    ("nyx_assassin", 80),
    ("obsidian_destroyer", 85),
    ("ogre_magi", 140),
    ("omniknight", 110),
    ("oracle", 125),
    ("phoenix", 105),
    ("puck", 110),
    ("queenofpain", 130),
    ("rattletrap", 150),
    ("rubick", 115),
    ("skeleton_king", 170),
    ("skywrath_mage", 110),
    ("slark", 125),
    ("sniper", 110),
    ("spectre", 80),
    ("spirit_breaker", 120),
    ("templar_assassin", 120),
    ("tiny", 50),
    ("troll_warlord", 125),
    ("undying", 200),
    ("ursa", 120),
    ("vengefulspirit", 135),
    ("viper", 120),
    ("warlock", 150),
    ("windrunner", 120),
    ("wisp", 130),
    ("witch_doctor", 125),
    ("zuus", 130),
];

const HERO_SCALE_BOTA: &[(&str, i64)] = &[
    ("bloomer", 125),
    ("boomer", 130),
    ("bot_bernard", 115),
    ("cole", 120),
    ("coomer", 120),
    ("ecce", 175),
    ("finger_dan", 120),
    ("forever", 130),
    ("ghillie", 80),
    ("gondola", 105),
    ("gothgirl", 110),
    ("howard", 120),
    ("lankdad", 150),
    ("neckbeard", 130),
    ("night_stalker", 120),
    ("noscope", 165),
    ("npc", 120),
    ("sanic", 120),
    ("shoop", 200),
    ("spurdo", 150),
    ("tradwife", 117),
    ("treant", 110),
    ("willie", 150),
    ("wojak", 95),
];

const FULL_SIZE: i64 = 100;

pub fn percent(pack: Pack, hero: &str) -> i64 {
    let own = forms::own_kind(pack, hero);
    let table = match pack {
        Pack::Moba => HERO_SCALE,
        Pack::Bota => HERO_SCALE_BOTA,
    };
    table.binary_search_by(|(name, _)| (*name).cmp(own)).map_or(FULL_SIZE, |at| table[at].1)
}

#[cfg(test)]
mod tests {
    use super::{percent, Pack, HERO_SCALE, HERO_SCALE_BOTA};

    #[test]
    fn listed_heroes_have_their_own_size_and_the_rest_are_full_size() {
        assert!(HERO_SCALE.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(HERO_SCALE_BOTA.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(percent(Pack::Moba, "tiny"), 50);
        assert_eq!(percent(Pack::Moba, "undying"), 200);
        assert_eq!(percent(Pack::Moba, "axe"), 100);
        assert_eq!(percent(Pack::Bota, "sanic"), 120);
        assert_eq!(percent(Pack::Bota, "tiny"), 100);
    }
}
