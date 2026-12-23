use super::forms;
use super::hero_acronyms;
use super::rules::Pack;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeroBase {
    pub kind: &'static str,
    pub name: &'static str,
    pub strength: i64,
    pub strength_gain: i64,
    pub agility: i64,
    pub agility_gain: i64,
    pub intelligence: i64,
    pub intelligence_gain: i64,
}

impl HeroBase {
    pub fn pairs(&self) -> [(i64, i64); 3] {
        [(self.strength, self.strength_gain), (self.agility, self.agility_gain), (self.intelligence, self.intelligence_gain)]
    }
}

pub const ATTRIBUTE_NAMES: [&str; 3] = ["Strength", "Agility", "Intelligence"];
const FALLBACK_GROUP: u8 = 1;

fn text_of(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|r| r.0.cmp(key)).ok().map(|i| table[i].1)
}

fn base_in(table: &'static [HeroBase], kind: &str) -> Option<&'static HeroBase> {
    table.binary_search_by(|r| r.kind.cmp(kind)).ok().map(|i| &table[i])
}

fn table_key(pack: Pack, kind: &str) -> &str {
    match (pack, forms::own_kind(pack, kind)) {
        (Pack::Bota, "dino") => "treant",
        (Pack::Bota, "grey") => "night_stalker",
        (_, own) => own,
    }
}

pub fn roles(pack: Pack, kind: &str) -> Option<&'static str> {
    match pack {
        Pack::Moba => text_of(&MOBA_ROLES, table_key(pack, kind)),
        Pack::Bota => text_of(&BOTA_ROLES, table_key(pack, kind)),
    }
}

pub fn fill(pack: Pack, kind: &str) -> Option<&'static HeroBase> {
    match pack {
        Pack::Moba => base_in(&MOBA_FILL, table_key(pack, kind)),
        Pack::Bota => base_in(&BOTA_FILL, table_key(pack, kind)),
    }
}

pub fn base(pack: Pack, kind: &str) -> Option<&'static HeroBase> {
    match pack {
        Pack::Moba => base_in(&MOBA_BASE, table_key(pack, kind)),
        Pack::Bota => base_in(&BOTA_BASE, table_key(pack, kind)),
    }
}

pub fn base_name(pack: Pack, kind: &str) -> Option<&'static str> {
    base(pack, kind).map(|b| b.name)
}

pub fn words(name: &str) -> String {
    let bare = name.strip_prefix("item_").unwrap_or(name);
    let mut out = String::with_capacity(bare.len());
    for word in bare.split('_').filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut letters = word.chars();
        out.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(letters.as_str());
    }
    out
}

pub fn hero_name(pack: Pack, kind: &str) -> String {
    let key = table_key(pack, kind);
    match pack {
        Pack::Moba => base_name(pack, kind).or_else(|| fill(pack, kind).map(|b| b.name)).or_else(|| text_of(&MOBA_NAMES, key)).map_or_else(|| words(key), str::to_owned),
        Pack::Bota => hero_acronyms::shown(pack, kind),
    }
}

pub fn hero_group(pack: Pack, kind: &str, catalogue_primary: Option<u8>) -> u8 {
    let table: &'static [(&'static str, u8)] = match pack {
        Pack::Moba => &MOBA_PRIMARY,
        Pack::Bota => &BOTA_PRIMARY,
    };
    let key = table_key(pack, kind);
    table
        .binary_search_by(|r| r.0.cmp(key))
        .ok()
        .map(|i| table[i].1)
        .or_else(|| catalogue_primary.filter(|&p| p <= 2).map(|p| p + 1))
        .unwrap_or(FALLBACK_GROUP)
}

fn hundredths(v: i64) -> String {
    format!("{}.{:02}", v / 100, v % 100)
}

pub fn base_line(entry: &HeroBase) -> String {
    let parts: Vec<String> = ATTRIBUTE_NAMES.iter().zip(entry.pairs()).map(|(name, (at, gain))| format!("{name} {}+{}", hundredths(at), hundredths(gain))).collect();
    parts.join("  ")
}

pub fn shop_kind(building: &str) -> Option<&'static str> {
    text_of(&SHOP_KIND, building)
}

pub static SHOP_KIND: [(&str, &str); 5] = [
    ("Ancient of Wonders", "home"),
    ("Cache of the Quel'thelan", "side"),
    ("Demonic Artifacts", "side"),
    ("Leragas The Vile", "secret"),
    ("Tomb of Relics", "home"),
];

pub static MOBA_NAMES: [(&str, &str); 8] = [
    ("centaur", "Centaur Warrunner"),
    ("furion", "Nature's Prophet"),
    ("nevermore", "Shadow Fiend"),
    ("rattletrap", "Clockwerk"),
    ("shredder", "Timbersaw"),
    ("treant", "Treant Protector"),
    ("wisp", "Io"),
    ("zuus", "Zeus"),
];

pub static MOBA_ROLES: [(&str, &str); 127] = [
    ("abaddon", "Support/Carry/Durable"),
    ("abyssal_underlord", "Support/Nuker/Disabler/Durable/Escape"),
    ("alchemist", "Carry/Support/Durable/Disabler/Initiator/Nuker/Jungler"),
    ("ancient_apparition", "Support/Disabler/Nuker"),
    ("antimage", "Carry/Escape/Nuker"),
    ("arc_warden", "Carry/Escape/Nuker"),
    ("axe", "Initiator/Durable/Disabler/Carry"),
    ("bane", "Support/Disabler/Nuker/Durable"),
    ("batrider", "Initiator/Disabler/Escape"),
    ("beastmaster", "Initiator/Disabler/Durable/Nuker/Jungler"),
    ("bloodseeker", "Carry/Disabler/Nuker/Initiator"),
    ("bounty_hunter", "Escape/Nuker"),
    ("brewmaster", "Carry/Initiator/Durable/Disabler/Nuker"),
    ("bristleback", "Carry/Durable/Initiator/Nuker"),
    ("broodmother", "Carry/Pusher/Escape/Nuker/Jungler"),
    ("centaur", "Durable/Initiator/Disabler/Nuker/Escape"),
    ("chaos_knight", "Carry/Disabler/Durable/Pusher/Initiator"),
    ("chen", "Support/Pusher/Jungler"),
    ("clinkz", "Carry/Escape/Pusher"),
    ("crystal_maiden", "Support/Disabler/Nuker"),
    ("dark_seer", "Initiator/Escape/Disabler/Jungler"),
    ("dark_willow", "Support/Nuker/Disabler/Escape"),
    ("dawnbreaker", "Carry/Durable"),
    ("dazzle", "Support/Nuker/Disabler"),
    ("death_prophet", "Carry/Pusher/Nuker/Disabler"),
    ("disruptor", "Support/Disabler/Nuker/Initiator"),
    ("doom_bringer", "Carry/Disabler/Initiator/Durable/Nuker/Jungler"),
    ("dragon_knight", "Carry/Pusher/Durable/Disabler/Initiator/Nuker"),
    ("drow_ranger", "Carry/Disabler/Pusher"),
    ("earth_spirit", "Nuker/Escape/Disabler/Initiator/Durable"),
    ("earthshaker", "Support/Initiator/Disabler/Nuker"),
    ("elder_titan", "Initiator/Disabler/Nuker/Durable"),
    ("ember_spirit", "Carry/Escape/Nuker/Disabler/Initiator"),
    ("enchantress", "Support/Pusher/Durable/Disabler/Jungler"),
    ("enigma", "Disabler/Initiator/Pusher/Jungler"),
    ("faceless_void", "Carry/Initiator/Disabler/Escape/Durable"),
    ("furion", "Carry/Pusher/Escape/Nuker/Jungler"),
    ("grimstroke", "Support/Nuker/Disabler/Escape"),
    ("gyrocopter", "Carry/Nuker/Disabler"),
    ("hoodwink", "Support/Nuker/Escape/Disabler"),
    ("huskar", "Carry/Durable/Initiator"),
    ("invoker", "Carry/Nuker/Disabler/Escape/Pusher"),
    ("jakiro", "Support/Nuker/Pusher/Disabler"),
    ("juggernaut", "Carry/Pusher/Escape"),
    ("keeper_of_the_light", "Support/Nuker/Disabler"),
    ("kez", "Carry/Escape/Disabler"),
    ("kunkka", "Carry/Support/Disabler/Initiator/Durable/Nuker"),
    ("largo", "Durable/Disabler/Support"),
    ("legion_commander", "Carry/Disabler/Initiator/Durable/Nuker"),
    ("leshrac", "Carry/Support/Nuker/Pusher/Disabler"),
    ("lich", "Support/Nuker"),
    ("life_stealer", "Carry/Durable/Escape/Disabler/Jungler"),
    ("lina", "Support/Carry/Nuker/Disabler"),
    ("lion", "Support/Disabler/Nuker/Initiator"),
    ("lone_druid", "Carry/Pusher/Durable/Jungler"),
    ("luna", "Carry/Nuker/Pusher"),
    ("lycan", "Carry/Pusher/Durable/Escape/Jungler"),
    ("magnataur", "Initiator/Disabler/Nuker/Escape"),
    ("marci", "Support/Carry/Initiator/Disabler/Escape"),
    ("mars", "Carry/Initiator/Disabler/Durable"),
    ("medusa", "Carry/Disabler/Durable"),
    ("meepo", "Carry/Escape/Nuker/Disabler/Initiator/Pusher"),
    ("mirana", "Carry/Support/Escape/Nuker/Disabler"),
    ("monkey_king", "Carry/Escape/Disabler/Initiator"),
    ("morphling", "Carry/Escape/Durable/Nuker/Disabler"),
    ("muerta", "Carry/Nuker/Disabler"),
    ("naga_siren", "Carry/Support/Pusher/Disabler/Initiator/Escape"),
    ("necrolyte", "Carry/Nuker/Durable/Disabler"),
    ("nevermore", "Carry/Nuker"),
    ("night_stalker", "Carry/Initiator/Durable/Disabler/Nuker"),
    ("nyx_assassin", "Disabler/Nuker/Initiator/Escape"),
    ("obsidian_destroyer", "Carry/Nuker/Disabler"),
    ("ogre_magi", "Support/Nuker/Disabler/Durable/Initiator"),
    ("omniknight", "Support/Durable/Nuker"),
    ("oracle", "Support/Nuker/Disabler/Escape"),
    ("pangolier", "Carry/Nuker/Disabler/Durable/Escape/Initiator"),
    ("phantom_assassin", "Carry/Escape"),
    ("phantom_lancer", "Carry/Escape/Pusher/Nuker"),
    ("phoenix", "Support/Nuker/Initiator/Escape/Disabler"),
    ("primal_beast", "Initiator/Durable/Disabler"),
    ("puck", "Initiator/Disabler/Escape/Nuker"),
    ("pudge", "Disabler/Initiator/Durable/Nuker"),
    ("pugna", "Nuker/Pusher"),
    ("queenofpain", "Carry/Nuker/Escape"),
    ("rattletrap", "Initiator/Disabler/Durable/Nuker"),
    ("razor", "Carry/Durable/Nuker/Pusher"),
    ("riki", "Carry/Escape/Disabler"),
    ("ringmaster", "Support/Nuker/Escape/Disabler"),
    ("rubick", "Support/Disabler/Nuker"),
    ("sand_king", "Initiator/Disabler/Support/Nuker/Escape"),
    ("shadow_demon", "Support/Disabler/Initiator/Nuker"),
    ("shadow_shaman", "Support/Pusher/Disabler/Nuker/Initiator"),
    ("shredder", "Nuker/Durable/Escape"),
    ("silencer", "Carry/Support/Disabler/Initiator/Nuker"),
    ("skeleton_king", "Carry/Support/Durable/Disabler/Initiator/Jungler"),
    ("skywrath_mage", "Support/Nuker/Disabler"),
    ("slardar", "Carry/Durable/Initiator/Disabler/Escape"),
    ("slark", "Carry/Escape/Disabler/Nuker"),
    ("snapfire", "Support/Nuker/Disabler/Escape"),
    ("sniper", "Carry/Nuker"),
    ("spectre", "Carry/Durable/Escape"),
    ("spirit_breaker", "Carry/Initiator/Disabler/Durable/Escape"),
    ("storm_spirit", "Carry/Escape/Nuker/Initiator/Disabler"),
    ("sven", "Carry/Disabler/Initiator/Durable/Nuker"),
    ("techies", "Nuker/Disabler"),
    ("templar_assassin", "Carry/Escape"),
    ("terrorblade", "Carry/Pusher/Nuker"),
    ("tidehunter", "Initiator/Durable/Disabler/Nuker/Carry"),
    ("tinker", "Carry/Nuker/Pusher"),
    ("tiny", "Carry/Nuker/Pusher/Initiator/Durable/Disabler"),
    ("treant", "Support/Initiator/Durable/Disabler/Escape"),
    ("troll_warlord", "Carry/Pusher/Disabler/Durable"),
    ("tusk", "Initiator/Disabler/Nuker"),
    ("undying", "Support/Durable/Disabler/Nuker"),
    ("ursa", "Carry/Durable/Disabler/Jungler"),
    ("vengefulspirit", "Support/Initiator/Disabler/Nuker/Escape"),
    ("venomancer", "Support/Nuker/Initiator/Pusher/Disabler"),
    ("viper", "Carry/Durable/Initiator/Disabler"),
    ("visage", "Support/Nuker/Durable/Disabler/Pusher"),
    ("void_spirit", "Carry/Escape/Nuker/Disabler"),
    ("warlock", "Support/Initiator/Disabler"),
    ("weaver", "Carry/Escape"),
    ("windrunner", "Carry/Support/Disabler/Escape/Nuker"),
    ("winter_wyvern", "Support/Disabler/Nuker"),
    ("wisp", "Support/Escape/Nuker"),
    ("witch_doctor", "Support/Nuker/Disabler"),
    ("zuus", "Nuker/Carry"),
];

pub static MOBA_FILL: [HeroBase; 15] = [
    HeroBase { kind: "dark_willow", name: "Dark Willow", strength: 2000, strength_gain: 200, agility: 1800, agility_gain: 160, intelligence: 2100, intelligence_gain: 350 },
    HeroBase { kind: "dawnbreaker", name: "Dawnbreaker", strength: 2500, strength_gain: 340, agility: 1400, agility_gain: 170, intelligence: 2000, intelligence_gain: 200 },
    HeroBase { kind: "grimstroke", name: "Grimstroke", strength: 2100, strength_gain: 240, agility: 1800, agility_gain: 190, intelligence: 2500, intelligence_gain: 380 },
    HeroBase { kind: "hoodwink", name: "Hoodwink", strength: 1700, strength_gain: 200, agility: 2500, agility_gain: 360, intelligence: 2100, intelligence_gain: 290 },
    HeroBase { kind: "kez", name: "Kez", strength: 2000, strength_gain: 280, agility: 2700, agility_gain: 350, intelligence: 2000, intelligence_gain: 170 },
    HeroBase { kind: "largo", name: "Largo", strength: 2400, strength_gain: 360, agility: 1400, agility_gain: 130, intelligence: 2100, intelligence_gain: 260 },
    HeroBase { kind: "marci", name: "Marci", strength: 2300, strength_gain: 320, agility: 2000, agility_gain: 220, intelligence: 1900, intelligence_gain: 190 },
    HeroBase { kind: "mars", name: "Mars", strength: 2300, strength_gain: 370, agility: 1800, agility_gain: 170, intelligence: 2100, intelligence_gain: 220 },
    HeroBase { kind: "monkey_king", name: "Monkey King", strength: 1900, strength_gain: 280, agility: 2400, agility_gain: 370, intelligence: 2000, intelligence_gain: 180 },
    HeroBase { kind: "muerta", name: "Muerta", strength: 1900, strength_gain: 200, agility: 2100, agility_gain: 270, intelligence: 2300, intelligence_gain: 360 },
    HeroBase { kind: "pangolier", name: "Pangolier", strength: 2000, strength_gain: 270, agility: 1800, agility_gain: 320, intelligence: 1600, intelligence_gain: 250 },
    HeroBase { kind: "primal_beast", name: "Primal Beast", strength: 2600, strength_gain: 430, agility: 1500, agility_gain: 100, intelligence: 1600, intelligence_gain: 170 },
    HeroBase { kind: "ringmaster", name: "Ring Master", strength: 2100, strength_gain: 210, agility: 1100, agility_gain: 160, intelligence: 2500, intelligence_gain: 300 },
    HeroBase { kind: "snapfire", name: "Snapfire", strength: 2100, strength_gain: 350, agility: 1600, agility_gain: 190, intelligence: 2100, intelligence_gain: 220 },
    HeroBase { kind: "void_spirit", name: "Void Spirit", strength: 2200, strength_gain: 260, agility: 2100, agility_gain: 220, intelligence: 2400, intelligence_gain: 310 },
];

pub static MOBA_BASE: [HeroBase; 69] = [
    HeroBase { kind: "alchemist", name: "Alchemist", strength: 2500, strength_gain: 180, agility: 1100, agility_gain: 120, intelligence: 2500, intelligence_gain: 180 },
    HeroBase { kind: "ancient_apparition", name: "Ancient Apparition", strength: 1800, strength_gain: 140, agility: 2000, agility_gain: 220, intelligence: 2500, intelligence_gain: 260 },
    HeroBase { kind: "antimage", name: "Anti-Mage", strength: 2200, strength_gain: 160, agility: 2200, agility_gain: 280, intelligence: 1500, intelligence_gain: 180 },
    HeroBase { kind: "arc_warden", name: "Arc Warden", strength: 2400, strength_gain: 190, agility: 1500, agility_gain: 180, intelligence: 2400, intelligence_gain: 210 },
    HeroBase { kind: "axe", name: "Axe", strength: 2500, strength_gain: 250, agility: 2000, agility_gain: 220, intelligence: 1800, intelligence_gain: 160 },
    HeroBase { kind: "bane", name: "Bane Elemental", strength: 2200, strength_gain: 210, agility: 2200, agility_gain: 210, intelligence: 2200, intelligence_gain: 210 },
    HeroBase { kind: "batrider", name: "Batrider", strength: 2300, strength_gain: 240, agility: 1500, agility_gain: 150, intelligence: 2400, intelligence_gain: 250 },
    HeroBase { kind: "beastmaster", name: "Beastmaster", strength: 2300, strength_gain: 220, agility: 1800, agility_gain: 160, intelligence: 1600, intelligence_gain: 190 },
    HeroBase { kind: "bloodseeker", name: "Bloodseeker", strength: 2300, strength_gain: 200, agility: 2400, agility_gain: 300, intelligence: 1800, intelligence_gain: 170 },
    HeroBase { kind: "bounty_hunter", name: "Bounty Hunter", strength: 1700, strength_gain: 180, agility: 2100, agility_gain: 300, intelligence: 1900, intelligence_gain: 200 },
    HeroBase { kind: "brewmaster", name: "Pandaren Brewmaster", strength: 2300, strength_gain: 290, agility: 2200, agility_gain: 195, intelligence: 1400, intelligence_gain: 125 },
    HeroBase { kind: "bristleback", name: "Bristleback", strength: 2200, strength_gain: 220, agility: 1700, agility_gain: 180, intelligence: 1400, intelligence_gain: 280 },
    HeroBase { kind: "broodmother", name: "Broodmother", strength: 1700, strength_gain: 250, agility: 1800, agility_gain: 220, intelligence: 1800, intelligence_gain: 200 },
    HeroBase { kind: "chaos_knight", name: "Chaos Knight", strength: 2000, strength_gain: 290, agility: 1400, agility_gain: 210, intelligence: 1600, intelligence_gain: 160 },
    HeroBase { kind: "crystal_maiden", name: "Crystal Maiden", strength: 1600, strength_gain: 170, agility: 1600, agility_gain: 160, intelligence: 1600, intelligence_gain: 290 },
    HeroBase { kind: "dark_seer", name: "Dark Seer", strength: 2200, strength_gain: 230, agility: 1200, agility_gain: 120, intelligence: 2700, intelligence_gain: 270 },
    HeroBase { kind: "death_prophet", name: "Death Prophet", strength: 1900, strength_gain: 190, agility: 1400, agility_gain: 140, intelligence: 2000, intelligence_gain: 300 },
    HeroBase { kind: "disruptor", name: "Disruptor", strength: 1900, strength_gain: 190, agility: 1500, agility_gain: 140, intelligence: 2200, intelligence_gain: 250 },
    HeroBase { kind: "doom_bringer", name: "Doom Bringer", strength: 2600, strength_gain: 320, agility: 1100, agility_gain: 90, intelligence: 1300, intelligence_gain: 210 },
    HeroBase { kind: "dragon_knight", name: "Dragon Knight", strength: 2100, strength_gain: 280, agility: 1700, agility_gain: 220, intelligence: 1500, intelligence_gain: 170 },
    HeroBase { kind: "drow_ranger", name: "Drow Ranger", strength: 1700, strength_gain: 190, agility: 2600, agility_gain: 190, intelligence: 1500, intelligence_gain: 140 },
    HeroBase { kind: "earth_spirit", name: "Earth Spirit", strength: 2100, strength_gain: 290, agility: 1700, agility_gain: 150, intelligence: 1800, intelligence_gain: 210 },
    HeroBase { kind: "earthshaker", name: "Earthshaker", strength: 2200, strength_gain: 290, agility: 1200, agility_gain: 140, intelligence: 1600, intelligence_gain: 180 },
    HeroBase { kind: "ember_spirit", name: "Ember Spirit", strength: 1900, strength_gain: 200, agility: 2200, agility_gain: 180, intelligence: 2000, intelligence_gain: 180 },
    HeroBase { kind: "enchantress", name: "Enchantress", strength: 1600, strength_gain: 100, agility: 1900, agility_gain: 180, intelligence: 1600, intelligence_gain: 280 },
    HeroBase { kind: "enigma", name: "Enigma", strength: 1700, strength_gain: 210, agility: 1400, agility_gain: 100, intelligence: 2000, intelligence_gain: 340 },
    HeroBase { kind: "faceless_void", name: "Faceless Void", strength: 2300, strength_gain: 160, agility: 2300, agility_gain: 265, intelligence: 1500, intelligence_gain: 150 },
    HeroBase { kind: "gyrocopter", name: "Gyrocopter", strength: 1800, strength_gain: 180, agility: 2400, agility_gain: 280, intelligence: 1900, intelligence_gain: 210 },
    HeroBase { kind: "invoker", name: "Invoker", strength: 1900, strength_gain: 170, agility: 2000, agility_gain: 190, intelligence: 1800, intelligence_gain: 300 },
    HeroBase { kind: "juggernaut", name: "Juggernaut", strength: 2000, strength_gain: 190, agility: 2600, agility_gain: 240, intelligence: 1400, intelligence_gain: 140 },
    HeroBase { kind: "keeper_of_the_light", name: "Keeper of the Light", strength: 1600, strength_gain: 180, agility: 1500, agility_gain: 160, intelligence: 2200, intelligence_gain: 280 },
    HeroBase { kind: "legion_commander", name: "Legion Commander", strength: 2600, strength_gain: 260, agility: 1800, agility_gain: 170, intelligence: 2000, intelligence_gain: 220 },
    HeroBase { kind: "lich", name: "Lich", strength: 1800, strength_gain: 155, agility: 1500, agility_gain: 200, intelligence: 1800, intelligence_gain: 325 },
    HeroBase { kind: "life_stealer", name: "Lifestealer", strength: 2500, strength_gain: 240, agility: 1800, agility_gain: 190, intelligence: 1500, intelligence_gain: 175 },
    HeroBase { kind: "lone_druid", name: "Lone Druid", strength: 1700, strength_gain: 210, agility: 2400, agility_gain: 270, intelligence: 1300, intelligence_gain: 140 },
    HeroBase { kind: "magnataur", name: "Magnataur", strength: 2100, strength_gain: 275, agility: 1500, agility_gain: 250, intelligence: 1900, intelligence_gain: 165 },
    HeroBase { kind: "morphling", name: "Morphling", strength: 1900, strength_gain: 200, agility: 2400, agility_gain: 340, intelligence: 1700, intelligence_gain: 150 },
    HeroBase { kind: "naga_siren", name: "Naga Siren", strength: 2100, strength_gain: 230, agility: 2100, agility_gain: 275, intelligence: 1800, intelligence_gain: 195 },
    HeroBase { kind: "necrolyte", name: "Necrolyte", strength: 1600, strength_gain: 200, agility: 1500, agility_gain: 170, intelligence: 2200, intelligence_gain: 250 },
    HeroBase { kind: "night_stalker", name: "Night Stalker", strength: 2300, strength_gain: 280, agility: 1800, agility_gain: 225, intelligence: 1600, intelligence_gain: 160 },
    HeroBase { kind: "obsidian_destroyer", name: "Obsidian Destroyer", strength: 1900, strength_gain: 230, agility: 2400, agility_gain: 200, intelligence: 2600, intelligence_gain: 330 },
    HeroBase { kind: "ogre_magi", name: "Ogre Magi", strength: 2300, strength_gain: 320, agility: 1400, agility_gain: 155, intelligence: 1700, intelligence_gain: 240 },
    HeroBase { kind: "omniknight", name: "Omniknight", strength: 2000, strength_gain: 265, agility: 1500, agility_gain: 175, intelligence: 1700, intelligence_gain: 180 },
    HeroBase { kind: "oracle", name: "Oracle", strength: 1800, strength_gain: 190, agility: 1500, agility_gain: 170, intelligence: 2300, intelligence_gain: 290 },
    HeroBase { kind: "phantom_assassin", name: "Phantom Assassin", strength: 2000, strength_gain: 185, agility: 2300, agility_gain: 315, intelligence: 1300, intelligence_gain: 100 },
    HeroBase { kind: "phantom_lancer", name: "Phantom Lancer", strength: 2100, strength_gain: 210, agility: 2900, agility_gain: 260, intelligence: 2100, intelligence_gain: 200 },
    HeroBase { kind: "phoenix", name: "Phoenix", strength: 1700, strength_gain: 290, agility: 1200, agility_gain: 130, intelligence: 1800, intelligence_gain: 180 },
    HeroBase { kind: "queenofpain", name: "Queen of Pain", strength: 1600, strength_gain: 170, agility: 1800, agility_gain: 200, intelligence: 2400, intelligence_gain: 250 },
    HeroBase { kind: "sand_king", name: "Sand King", strength: 1800, strength_gain: 260, agility: 1900, agility_gain: 210, intelligence: 1600, intelligence_gain: 180 },
    HeroBase { kind: "shadow_demon", name: "Shadow Demon", strength: 1700, strength_gain: 190, agility: 1800, agility_gain: 220, intelligence: 2300, intelligence_gain: 270 },
    HeroBase { kind: "shadow_shaman", name: "Shadow Shaman", strength: 2100, strength_gain: 180, agility: 1600, agility_gain: 160, intelligence: 2100, intelligence_gain: 300 },
    HeroBase { kind: "silencer", name: "Silencer", strength: 1700, strength_gain: 220, agility: 1600, agility_gain: 300, intelligence: 2700, intelligence_gain: 250 },
    HeroBase { kind: "skeleton_king", name: "Skeleton King", strength: 2200, strength_gain: 290, agility: 1800, agility_gain: 170, intelligence: 1800, intelligence_gain: 160 },
    HeroBase { kind: "skywrath_mage", name: "Skywrath Mage", strength: 1900, strength_gain: 150, agility: 1300, agility_gain: 80, intelligence: 2700, intelligence_gain: 360 },
    HeroBase { kind: "spectre", name: "Spectre", strength: 1900, strength_gain: 200, agility: 2300, agility_gain: 180, intelligence: 1600, intelligence_gain: 190 },
    HeroBase { kind: "spirit_breaker", name: "Spiritbreaker", strength: 2900, strength_gain: 240, agility: 1700, agility_gain: 170, intelligence: 1400, intelligence_gain: 180 },
    HeroBase { kind: "storm_spirit", name: "Storm Spirit", strength: 1900, strength_gain: 150, agility: 2200, agility_gain: 180, intelligence: 2400, intelligence_gain: 310 },
    HeroBase { kind: "templar_assassin", name: "Templar Assassin", strength: 1800, strength_gain: 210, agility: 2300, agility_gain: 270, intelligence: 2000, intelligence_gain: 200 },
    HeroBase { kind: "tidehunter", name: "Tidehunter", strength: 2200, strength_gain: 300, agility: 1500, agility_gain: 150, intelligence: 1600, intelligence_gain: 170 },
    HeroBase { kind: "tinker", name: "Tinker", strength: 1700, strength_gain: 200, agility: 1300, agility_gain: 120, intelligence: 2700, intelligence_gain: 220 },
    HeroBase { kind: "troll_warlord", name: "Troll Warlord", strength: 1900, strength_gain: 220, agility: 2100, agility_gain: 275, intelligence: 1300, intelligence_gain: 100 },
    HeroBase { kind: "tusk", name: "Tuskarr", strength: 2300, strength_gain: 230, agility: 2300, agility_gain: 210, intelligence: 1800, intelligence_gain: 170 },
    HeroBase { kind: "undying", name: "Undying", strength: 2200, strength_gain: 210, agility: 1000, agility_gain: 80, intelligence: 2700, intelligence_gain: 250 },
    HeroBase { kind: "vengefulspirit", name: "Vengeful Spirit", strength: 1800, strength_gain: 260, agility: 2700, agility_gain: 330, intelligence: 1500, intelligence_gain: 175 },
    HeroBase { kind: "venomancer", name: "Venomancer", strength: 1800, strength_gain: 185, agility: 2200, agility_gain: 260, intelligence: 1500, intelligence_gain: 175 },
    HeroBase { kind: "warlock", name: "Warlock", strength: 1800, strength_gain: 250, agility: 1000, agility_gain: 100, intelligence: 2400, intelligence_gain: 270 },
    HeroBase { kind: "windrunner", name: "Windrunner", strength: 1500, strength_gain: 250, agility: 1700, agility_gain: 140, intelligence: 2200, intelligence_gain: 260 },
    HeroBase { kind: "winter_wyvern", name: "Winter Wyvern", strength: 2400, strength_gain: 210, agility: 1600, agility_gain: 190, intelligence: 2500, intelligence_gain: 310 },
    HeroBase { kind: "witch_doctor", name: "Witch Doctor", strength: 1600, strength_gain: 180, agility: 1300, agility_gain: 140, intelligence: 2400, intelligence_gain: 290 },
];

pub static MOBA_PRIMARY: [(&str, u8); 127] = [
    ("abaddon", 1),
    ("abyssal_underlord", 1),
    ("alchemist", 1),
    ("ancient_apparition", 3),
    ("antimage", 2),
    ("arc_warden", 2),
    ("axe", 1),
    ("bane", 3),
    ("batrider", 3),
    ("beastmaster", 1),
    ("bloodseeker", 2),
    ("bounty_hunter", 2),
    ("brewmaster", 1),
    ("bristleback", 1),
    ("broodmother", 2),
    ("centaur", 1),
    ("chaos_knight", 1),
    ("chen", 3),
    ("clinkz", 2),
    ("crystal_maiden", 3),
    ("dark_seer", 3),
    ("dark_willow", 3),
    ("dawnbreaker", 1),
    ("dazzle", 3),
    ("death_prophet", 3),
    ("disruptor", 3),
    ("doom_bringer", 1),
    ("dragon_knight", 1),
    ("drow_ranger", 2),
    ("earth_spirit", 1),
    ("earthshaker", 1),
    ("elder_titan", 1),
    ("ember_spirit", 2),
    ("enchantress", 3),
    ("enigma", 3),
    ("faceless_void", 2),
    ("furion", 3),
    ("grimstroke", 3),
    ("gyrocopter", 2),
    ("hoodwink", 2),
    ("huskar", 1),
    ("invoker", 3),
    ("jakiro", 3),
    ("juggernaut", 2),
    ("keeper_of_the_light", 3),
    ("kez", 2),
    ("kunkka", 1),
    ("largo", 1),
    ("legion_commander", 1),
    ("leshrac", 3),
    ("lich", 3),
    ("life_stealer", 1),
    ("lina", 3),
    ("lion", 3),
    ("lone_druid", 2),
    ("luna", 2),
    ("lycan", 1),
    ("magnataur", 1),
    ("marci", 1),
    ("mars", 1),
    ("medusa", 2),
    ("meepo", 2),
    ("mirana", 2),
    ("monkey_king", 2),
    ("morphling", 2),
    ("muerta", 3),
    ("naga_siren", 2),
    ("necrolyte", 3),
    ("nevermore", 2),
    ("night_stalker", 1),
    ("nyx_assassin", 2),
    ("obsidian_destroyer", 3),
    ("ogre_magi", 3),
    ("omniknight", 1),
    ("oracle", 3),
    ("pangolier", 2),
    ("phantom_assassin", 2),
    ("phantom_lancer", 2),
    ("phoenix", 1),
    ("primal_beast", 1),
    ("puck", 3),
    ("pudge", 1),
    ("pugna", 3),
    ("queenofpain", 3),
    ("rattletrap", 1),
    ("razor", 2),
    ("riki", 2),
    ("ringmaster", 3),
    ("rubick", 3),
    ("sand_king", 1),
    ("shadow_demon", 3),
    ("shadow_shaman", 3),
    ("shredder", 1),
    ("silencer", 3),
    ("skeleton_king", 1),
    ("skywrath_mage", 3),
    ("slardar", 1),
    ("slark", 2),
    ("snapfire", 1),
    ("sniper", 2),
    ("spectre", 2),
    ("spirit_breaker", 1),
    ("storm_spirit", 3),
    ("sven", 1),
    ("techies", 3),
    ("templar_assassin", 2),
    ("terrorblade", 2),
    ("tidehunter", 1),
    ("tinker", 3),
    ("tiny", 1),
    ("treant", 1),
    ("troll_warlord", 2),
    ("tusk", 1),
    ("undying", 1),
    ("ursa", 2),
    ("vengefulspirit", 2),
    ("venomancer", 2),
    ("viper", 2),
    ("visage", 3),
    ("void_spirit", 3),
    ("warlock", 3),
    ("weaver", 2),
    ("windrunner", 3),
    ("winter_wyvern", 3),
    ("wisp", 1),
    ("witch_doctor", 3),
    ("zuus", 3),
];

pub static BOTA_ROLES: [(&str, &str); 24] = [
    ("bloomer", "Support/Nuker/Disabler/Escape"),
    ("boomer", "Support/Escape/Nuker"),
    ("bot_bernard", "Initiator/Disabler/Nuker"),
    ("cole", "Nuker/Durable/Escape"),
    ("coomer", "Carry/Escape/Nuker"),
    ("ecce", "Support/Nuker/Escape/Disabler"),
    ("finger_dan", "Carry/Initiator/Disabler/Durable"),
    ("forever", "Carry/Nuker/Durable/Disabler"),
    ("ghillie", "Carry/Durable"),
    ("gondola", "Support/Nuker/Initiator/Escape/Disabler"),
    ("gothgirl", "Durable/Disabler/Support"),
    ("howard", "Nuker/Disabler"),
    ("lankdad", "Support/Carry/Initiator/Disabler/Escape"),
    ("neckbeard", "Carry/Disabler/Initiator/Durable/Nuker"),
    ("night_stalker", "Carry/Escape/Disabler"),
    ("noscope", "Support/Nuker/Disabler/Escape"),
    ("npc", "Carry/Support/Pusher/Disabler/Initiator/Escape"),
    ("sanic", "Initiator/Disabler/Nuker/Escape"),
    ("shoop", "Carry/Nuker/Disabler"),
    ("spurdo", "Initiator/Durable/Disabler"),
    ("tradwife", "Carry/Nuker/Disabler/Durable/Escape/Initiator"),
    ("treant", "Support/Initiator/Durable/Disabler/Escape"),
    ("willie", "Carry/Disabler/Durable"),
    ("wojak", "Support/Nuker/Disabler/Durable/Escape"),
];

pub static BOTA_FILL: [HeroBase; 11] = [
    HeroBase { kind: "bloomer", name: "Snapfire", strength: 2100, strength_gain: 350, agility: 1600, agility_gain: 190, intelligence: 2100, intelligence_gain: 220 },
    HeroBase { kind: "ecce", name: "Ring Master", strength: 2100, strength_gain: 210, agility: 1100, agility_gain: 160, intelligence: 2500, intelligence_gain: 300 },
    HeroBase { kind: "finger_dan", name: "Mars", strength: 2300, strength_gain: 370, agility: 1800, agility_gain: 170, intelligence: 2100, intelligence_gain: 220 },
    HeroBase { kind: "ghillie", name: "Dawnbreaker", strength: 2500, strength_gain: 340, agility: 1400, agility_gain: 170, intelligence: 2000, intelligence_gain: 200 },
    HeroBase { kind: "gothgirl", name: "Largo", strength: 2400, strength_gain: 360, agility: 1400, agility_gain: 130, intelligence: 2100, intelligence_gain: 260 },
    HeroBase { kind: "lankdad", name: "Marci", strength: 2300, strength_gain: 320, agility: 2000, agility_gain: 220, intelligence: 1900, intelligence_gain: 190 },
    HeroBase { kind: "night_stalker", name: "Kez", strength: 2000, strength_gain: 280, agility: 2700, agility_gain: 350, intelligence: 2000, intelligence_gain: 170 },
    HeroBase { kind: "noscope", name: "Grimstroke", strength: 2100, strength_gain: 240, agility: 1800, agility_gain: 190, intelligence: 2500, intelligence_gain: 380 },
    HeroBase { kind: "shoop", name: "Muerta", strength: 1900, strength_gain: 200, agility: 2100, agility_gain: 270, intelligence: 2300, intelligence_gain: 360 },
    HeroBase { kind: "spurdo", name: "Primal Beast", strength: 2600, strength_gain: 430, agility: 1500, agility_gain: 100, intelligence: 1600, intelligence_gain: 170 },
    HeroBase { kind: "tradwife", name: "Pangolier", strength: 2000, strength_gain: 270, agility: 1800, agility_gain: 320, intelligence: 1600, intelligence_gain: 250 },
];

pub static BOTA_BASE: [HeroBase; 24] = [
    HeroBase { kind: "bloomer", name: "Oracle", strength: 1800, strength_gain: 190, agility: 1500, agility_gain: 170, intelligence: 2300, intelligence_gain: 290 },
    HeroBase { kind: "boomer", name: "Spectre", strength: 1900, strength_gain: 200, agility: 2300, agility_gain: 180, intelligence: 1600, intelligence_gain: 190 },
    HeroBase { kind: "bot_bernard", name: "Tuskarr", strength: 2300, strength_gain: 230, agility: 2300, agility_gain: 210, intelligence: 1800, intelligence_gain: 170 },
    HeroBase { kind: "cole", name: "Keeper of the Light", strength: 1600, strength_gain: 180, agility: 1500, agility_gain: 160, intelligence: 2200, intelligence_gain: 280 },
    HeroBase { kind: "coomer", name: "Arc Warden", strength: 2400, strength_gain: 190, agility: 1500, agility_gain: 180, intelligence: 2400, intelligence_gain: 210 },
    HeroBase { kind: "ecce", name: "Troll Warlord", strength: 1900, strength_gain: 220, agility: 2100, agility_gain: 275, intelligence: 1300, intelligence_gain: 100 },
    HeroBase { kind: "finger_dan", name: "Bounty Hunter", strength: 1700, strength_gain: 180, agility: 2100, agility_gain: 300, intelligence: 1900, intelligence_gain: 200 },
    HeroBase { kind: "forever", name: "Necrolyte", strength: 1600, strength_gain: 200, agility: 1500, agility_gain: 170, intelligence: 2200, intelligence_gain: 250 },
    HeroBase { kind: "ghillie", name: "Skeleton King", strength: 2200, strength_gain: 290, agility: 1800, agility_gain: 170, intelligence: 1800, intelligence_gain: 160 },
    HeroBase { kind: "gondola", name: "Phoenix", strength: 1700, strength_gain: 290, agility: 1200, agility_gain: 130, intelligence: 1800, intelligence_gain: 180 },
    HeroBase { kind: "gothgirl", name: "Skywrath Mage", strength: 1900, strength_gain: 150, agility: 1300, agility_gain: 80, intelligence: 2700, intelligence_gain: 360 },
    HeroBase { kind: "howard", name: "Ember Spirit", strength: 1900, strength_gain: 200, agility: 2200, agility_gain: 180, intelligence: 2000, intelligence_gain: 180 },
    HeroBase { kind: "lankdad", name: "Enigma", strength: 1700, strength_gain: 210, agility: 1400, agility_gain: 100, intelligence: 2000, intelligence_gain: 340 },
    HeroBase { kind: "neckbeard", name: "Legion Commander", strength: 2600, strength_gain: 260, agility: 1800, agility_gain: 170, intelligence: 2000, intelligence_gain: 220 },
    HeroBase { kind: "night_stalker", name: "Silencer", strength: 1700, strength_gain: 220, agility: 1600, agility_gain: 300, intelligence: 2700, intelligence_gain: 250 },
    HeroBase { kind: "noscope", name: "Bristleback", strength: 2200, strength_gain: 220, agility: 1700, agility_gain: 180, intelligence: 1400, intelligence_gain: 280 },
    HeroBase { kind: "npc", name: "Naga Siren", strength: 2100, strength_gain: 230, agility: 2100, agility_gain: 275, intelligence: 1800, intelligence_gain: 195 },
    HeroBase { kind: "sanic", name: "Magnataur", strength: 2100, strength_gain: 275, agility: 1500, agility_gain: 250, intelligence: 1900, intelligence_gain: 165 },
    HeroBase { kind: "shoop", name: "Undying", strength: 2200, strength_gain: 210, agility: 1000, agility_gain: 80, intelligence: 2700, intelligence_gain: 250 },
    HeroBase { kind: "spurdo", name: "Bane Elemental", strength: 2200, strength_gain: 210, agility: 2200, agility_gain: 210, intelligence: 2200, intelligence_gain: 210 },
    HeroBase { kind: "tradwife", name: "Winter Wyvern", strength: 2400, strength_gain: 210, agility: 1600, agility_gain: 190, intelligence: 2500, intelligence_gain: 310 },
    HeroBase { kind: "treant", name: "Gyrocopter", strength: 1800, strength_gain: 180, agility: 2400, agility_gain: 280, intelligence: 1900, intelligence_gain: 210 },
    HeroBase { kind: "willie", name: "Pandaren Brewmaster", strength: 2300, strength_gain: 290, agility: 2200, agility_gain: 195, intelligence: 1400, intelligence_gain: 125 },
    HeroBase { kind: "wojak", name: "Disruptor", strength: 1900, strength_gain: 190, agility: 1500, agility_gain: 140, intelligence: 2200, intelligence_gain: 250 },
];

pub static BOTA_PRIMARY: [(&str, u8); 24] = [
    ("bloomer", 1),
    ("boomer", 1),
    ("bot_bernard", 3),
    ("cole", 1),
    ("coomer", 3),
    ("ecce", 3),
    ("finger_dan", 1),
    ("forever", 3),
    ("ghillie", 1),
    ("gondola", 3),
    ("gothgirl", 1),
    ("howard", 3),
    ("lankdad", 2),
    ("neckbeard", 1),
    ("night_stalker", 2),
    ("noscope", 3),
    ("npc", 2),
    ("sanic", 1),
    ("shoop", 3),
    ("spurdo", 1),
    ("tradwife", 2),
    ("treant", 1),
    ("willie", 3),
    ("wojak", 2),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bota_hero_has_a_name_roles_a_group_and_base_attributes() {
        for hero in Pack::Bota.roster().heroes {
            assert_ne!(hero_name(Pack::Bota, hero), *hero, "{hero} has no readable name");
            assert!(roles(Pack::Bota, hero).is_some() && base(Pack::Bota, hero).is_some(), "{hero}");
        }
        assert_eq!((hero_group(Pack::Bota, "dino", None), hero_group(Pack::Bota, "grey", None)), (1, 2));
    }

    #[test]
    fn every_hero_of_both_packs_is_shown_by_a_name_of_its_own_and_never_by_its_id() {
        for pack in [Pack::Moba, Pack::Bota] {
            let names: Vec<String> = pack.roster().heroes.iter().map(|kind| hero_name(pack, kind)).collect();
            for (kind, name) in pack.roster().heroes.iter().zip(&names) {
                assert!(name != kind && !name.contains('_') && name.starts_with(|c: char| c.is_ascii_uppercase()), "{pack:?}: {kind} is shown as {name}");
                assert_eq!(names.iter().filter(|other| *other == name).count(), 1, "{pack:?}: two heroes are called {name}");
            }
        }
        assert!(MOBA_NAMES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn hero_cards_read_name_group_and_base_attributes_of_their_pack() {
        assert_eq!(hero_name(Pack::Moba, "antimage"), "Anti-Mage");
        assert_eq!(hero_name(Pack::Moba, "pudge"), "Pudge");
        assert_eq!(hero_name(Pack::Moba, "zuus"), "Zeus");
        assert_eq!(hero_name(Pack::Moba, "mars"), "Mars");
        assert_eq!(hero_name(Pack::Bota, "neckbeard"), "Neckbeard");
        assert_eq!(hero_group(Pack::Moba, "antimage", None), 2);
        assert_eq!(hero_group(Pack::Moba, "no_such_hero", Some(2)), 3);
        assert_eq!(hero_group(Pack::Moba, "no_such_hero", None), 1);
        assert_eq!(roles(Pack::Moba, "axe"), Some("Initiator/Durable/Disabler/Carry"));
        let mars = fill(Pack::Moba, "mars").expect("mars");
        assert_eq!(base_line(mars), "Strength 23.00+3.70  Agility 18.00+1.70  Intelligence 21.00+2.20");
        assert_eq!(shop_kind("Leragas The Vile"), Some("secret"));
    }

    #[test]
    fn every_table_is_sorted_for_its_search() {
        assert!(MOBA_ROLES.windows(2).all(|w| w[0].0 < w[1].0) && BOTA_ROLES.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(MOBA_PRIMARY.windows(2).all(|w| w[0].0 < w[1].0) && BOTA_PRIMARY.windows(2).all(|w| w[0].0 < w[1].0));
        for table in [&MOBA_FILL[..], &BOTA_FILL[..], &MOBA_BASE[..], &BOTA_BASE[..]] {
            assert!(table.windows(2).all(|w| w[0].kind < w[1].kind));
        }
        assert!(SHOP_KIND.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
