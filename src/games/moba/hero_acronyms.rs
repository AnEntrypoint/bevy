use super::forms;
use super::rules::Pack;

fn find(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|r| r.0.cmp(key)).ok().map(|i| table[i].1)
}

fn tables(pack: Pack) -> (&'static [(&'static str, &'static str)], &'static [(&'static str, &'static str)]) {
    match pack {
        Pack::Moba => (&PANEL_MOBA, &MOBA),
        Pack::Bota => (&PANEL_BOTA, &BOTA),
    }
}

pub fn of(pack: Pack, key: &str) -> Option<&'static str> {
    find(tables(pack).1, key)
}

pub fn shown(pack: Pack, kind: &str) -> String {
    let kind = forms::own_kind(pack, kind);
    of(pack, kind).unwrap_or(kind).to_owned()
}

pub fn panel(pack: Pack, kind: &str) -> &'static str {
    let kind = forms::own_kind(pack, kind);
    let (panel, base) = tables(pack);
    let name = super::ui_fill::base_name(pack, kind).unwrap_or("");
    find(panel, kind).or_else(|| find(base, kind)).or_else(|| find(panel, name)).or_else(|| find(base, name)).unwrap_or("?")
}

pub static MOBA: [(&str, &str); 127] = [
    ("Alchemist", "ALC"),
    ("Ancient Apparition", "AA"),
    ("Anti-Mage", "AM"),
    ("Arc Warden", "AW"),
    ("Axe", "AXE"),
    ("Bane Elemental", "BE"),
    ("Batrider", "BAT"),
    ("Beastmaster", "BEA"),
    ("Bloodseeker", "BLO"),
    ("Bounty Hunter", "BH"),
    ("Bristleback", "BRI"),
    ("Broodmother", "BRO"),
    ("Chaos Knight", "CK"),
    ("Crystal Maiden", "CM"),
    ("Dark Seer", "DS"),
    ("Death Prophet", "DP"),
    ("Disruptor", "DIS"),
    ("Doom Bringer", "DB"),
    ("Dragon Knight", "DK"),
    ("Drow Ranger", "DR"),
    ("Earth Spirit", "ESP"),
    ("Earthshaker", "EAR"),
    ("Ember Spirit", "ES"),
    ("Enchantress", "ENC"),
    ("Enigma", "ENI"),
    ("Faceless Void", "FV"),
    ("Gyrocopter", "GYR"),
    ("Invoker", "INV"),
    ("Juggernaut", "JUG"),
    ("Keeper of the Light", "KL"),
    ("Legion Commander", "LC"),
    ("Lich", "LIC"),
    ("Lifestealer", "LIF"),
    ("Lone Druid", "LD"),
    ("Magnataur", "MAG"),
    ("Morphling", "MOR"),
    ("Naga Siren", "NAG"),
    ("Necrolyte", "NEC"),
    ("Night Stalker", "NS"),
    ("Obsidian Destroyer", "OD"),
    ("Ogre Magi", "OM"),
    ("Omniknight", "OMN"),
    ("Oracle", "ORA"),
    ("Pandaren Brewmaster", "PB"),
    ("Phantom Assassin", "PA"),
    ("Phantom Lancer", "PL"),
    ("Phoenix", "PHO"),
    ("Queen of Pain", "QOP"),
    ("Sand King", "SK"),
    ("Shadow Demon", "SD"),
    ("Shadow Shaman", "SHS"),
    ("Silencer", "SIL"),
    ("Skeleton King", "WK"),
    ("Skywrath Mage", "SM"),
    ("Spectre", "SPE"),
    ("Spiritbreaker", "SPI"),
    ("Storm Spirit", "SS"),
    ("Templar Assassin", "TA"),
    ("Tidehunter", "TID"),
    ("Tinker", "TIK"),
    ("Troll Warlord", "TW"),
    ("Tuskarr", "TUS"),
    ("Undying", "UND"),
    ("Vengeful Spirit", "VS"),
    ("Venomancer", "VEN"),
    ("Warlock", "WAR"),
    ("Windrunner", "WIN"),
    ("Winter Wyvern", "WW"),
    ("Witch Doctor", "WD"),
    ("abaddon", "ABA"),
    ("abyssal_underlord", "ABY"),
    ("centaur", "CEN"),
    ("chen", "CHE"),
    ("clinkz", "CLI"),
    ("dark_willow", "DAR"),
    ("dawnbreaker", "DAW"),
    ("dazzle", "DAZ"),
    ("elder_titan", "ELD"),
    ("furion", "FUR"),
    ("grimstroke", "GRI"),
    ("hoodwink", "HOO"),
    ("huskar", "HUS"),
    ("jakiro", "JAK"),
    ("kez", "KEZ"),
    ("kunkka", "KUN"),
    ("largo", "LAR"),
    ("leshrac", "LES"),
    ("lina", "LIN"),
    ("lion", "LIO"),
    ("luna", "LUN"),
    ("lycan", "LYC"),
    ("marci", "MAC"),
    ("mars", "MAR"),
    ("medusa", "MED"),
    ("meepo", "MEE"),
    ("mirana", "MIR"),
    ("monkey_king", "MON"),
    ("muerta", "MUE"),
    ("nevermore", "NEV"),
    ("nyx_assassin", "NYX"),
    ("pangolier", "PAN"),
    ("primal_beast", "PRI"),
    ("puck", "PUC"),
    ("pudge", "PUD"),
    ("pugna", "PUG"),
    ("rattletrap", "RAT"),
    ("razor", "RAZ"),
    ("riki", "RIK"),
    ("ringmaster", "RIN"),
    ("rubick", "RUB"),
    ("shredder", "SHR"),
    ("slardar", "SLA"),
    ("slark", "SLR"),
    ("snapfire", "SNA"),
    ("sniper", "SNI"),
    ("sven", "SVE"),
    ("techies", "TEC"),
    ("terrorblade", "TER"),
    ("tiny", "TIN"),
    ("treant", "TRE"),
    ("ursa", "URS"),
    ("viper", "VIP"),
    ("visage", "VIS"),
    ("void_spirit", "VOI"),
    ("weaver", "WEA"),
    ("wisp", "WIS"),
    ("zuus", "ZUU"),
];

pub static BOTA: [(&str, &str); 24] = [
    ("bloomer", "Bloomer"),
    ("boomer", "Boomer"),
    ("bot_bernard", "Bot Bernard"),
    ("cole", "Cole"),
    ("coomer", "Coomer"),
    ("dino", "Dino"),
    ("ecce", "Ecce"),
    ("finger_dan", "Finger Dan"),
    ("forever", "Forever"),
    ("ghillie", "Ghillie"),
    ("gondola", "Gondola"),
    ("gothgirl", "Gothgirl"),
    ("grey", "Grey"),
    ("howard", "Howard"),
    ("lankdad", "Lankdad"),
    ("neckbeard", "Neckbeard"),
    ("noscope", "Noscope"),
    ("npc", "Npc"),
    ("sanic", "Sanic"),
    ("shoop", "Shoop"),
    ("spurdo", "Spurdo"),
    ("tradwife", "Tradwife"),
    ("willie", "Willie"),
    ("wojak", "Wojak"),
];

pub static PANEL_MOBA: [(&str, &str); 4] = [
    ("Earth Spirit", "ESP"),
    ("Naga Siren", "NAG"),
    ("Shadow Shaman", "SHS"),
    ("Skeleton King", "WK"),
];

pub static PANEL_BOTA: [(&str, &str); 24] = [
    ("bloomer", "bloomer"),
    ("boomer", "boomer"),
    ("bot_bernard", "bot_bernard"),
    ("cole", "cole"),
    ("coomer", "coomer"),
    ("dino", "dino"),
    ("ecce", "ecce"),
    ("finger_dan", "finger_dan"),
    ("forever", "forever"),
    ("ghillie", "ghillie"),
    ("gondola", "gondola"),
    ("gothgirl", "gothgirl"),
    ("grey", "grey"),
    ("howard", "howard"),
    ("lankdad", "lankdad"),
    ("neckbeard", "neckbeard"),
    ("noscope", "noscope"),
    ("npc", "npc"),
    ("sanic", "sanic"),
    ("shoop", "shoop"),
    ("spurdo", "spurdo"),
    ("tradwife", "tradwife"),
    ("willie", "willie"),
    ("wojak", "wojak"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_shows_the_acronym_of_a_kind_or_the_kind_itself() {
        for table in [&MOBA[..], &BOTA[..], &PANEL_MOBA[..], &PANEL_BOTA[..]] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0));
        }
        assert_eq!(shown(Pack::Moba, "pudge"), "PUD");
        assert_eq!(shown(Pack::Moba, "antimage"), "antimage");
        assert_eq!(shown(Pack::Bota, "npc"), "Npc");
    }

    #[test]
    fn the_hero_tiles_look_a_hero_up_by_its_full_name_and_the_panel_table_wins() {
        assert_eq!(panel(Pack::Moba, "antimage"), "AM");
        assert_eq!(panel(Pack::Moba, "skeleton_king"), "WK");
        assert_eq!(panel(Pack::Bota, "npc"), "npc");
        assert_eq!(panel(Pack::Moba, "no_such_hero"), "?");
    }
}
