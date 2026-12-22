use std::collections::BTreeSet;

use super::game::Game;
use super::hero_sides;

const SEATS_PER_SIDE: usize = 5;
const FIRST_SEED: i64 = 12_345;
const SEED_STEP: i64 = 7_919;
const DISPLAY_SECONDS: f64 = 20.0;

const NAMES: &[(&str, &str)] = &[
    ("ap", "allpick"),
    ("ar", "allrandom"),
    ("lm", "leaguemode"),
    ("mm", "mirrormatch"),
    ("tr", "teamrandom"),
    ("dm", "deathmatch"),
    ("mr", "moderandom"),
    ("sp", "shuffleplayers"),
    ("aa", "allagility"),
    ("ai", "allintelligence"),
    ("as", "allstrength"),
    ("id", "itemdrop"),
    ("np", "nopowerups"),
    ("sc", "supercreeps"),
    ("em", "easymode"),
    ("du", "duplicatemode"),
    ("sh", "samehero"),
    ("vr", "voterandom"),
    ("rv", "reverse"),
    ("rd", "randomdraft"),
    ("om", "onlymid"),
    ("xl", "extendedleague"),
    ("nm", "nomid"),
    ("nt", "notop"),
    ("nb", "nobot"),
    ("ns", "noswap"),
    ("nr", "norepick"),
    ("cd", "captainsdraft"),
    ("sd", "singledraft"),
    ("pm", "poolingmode"),
    ("oi", "observerinfo"),
    ("mi", "miniheroes"),
    ("cm", "captainsmode"),
    ("fr", "fastrespawn"),
    ("mo", "meleeonly"),
    ("ro", "rangeonly"),
    ("er", "experimentalrunes"),
    ("rs", "randomside"),
    ("so", "switchon"),
    ("zm", "zoommode"),
    ("cp", "capturepoint"),
    ("ub", "unban"),
    ("tt", "tagteam"),
    ("x", "extended"),
];

const DISPLAY: &[(&str, &str)] = &[
    ("ap", "All Pick"),
    ("oi", "Observer Info"),
    ("so", "Switch On"),
    ("x", "Extended"),
    ("ar", "All Random"),
    ("aa", "All Agility"),
    ("ai", "All Intelligence"),
    ("as", "All Strength"),
    ("ro", "Range Only"),
    ("mo", "Melee Only"),
    ("du", "Duplicate Mode"),
    ("sh", "Same Hero"),
    ("sc", "Super Creeps"),
    ("fr", "Fast Respawn"),
    ("np", "No Powerups"),
    ("em", "Easy Mode"),
    ("mi", "Mini Heroes"),
    ("id", "Item Drop"),
    ("cm", "Captains Mode"),
    ("cd", "Captains Draft"),
    ("rd", "Random Draft"),
    ("sd", "Single Draft"),
    ("rv", "Reverse"),
];

pub const BUTTONS: &[&str] = &[
    "ap", "ar", "aa", "ai", "as", "ro", "mo", "du", "sh", "sc", "fr", "np", "em", "mi", "id", "cm", "cd", "rd", "sd", "rv", "oi", "so", "x",
];

const PICKED_FOR_THE_PLAYER: &[&str] = &["ar", "sh", "cm", "cd", "rd", "sd", "rv"];

const CONFLICTS: &[(&str, &str, &[&str])] = &[
    ("ar", "invalid", &["cm", "ap", "tr", "mr", "rv", "rd", "cd", "sd", "tt"]),
    ("ap", "invalid", &["tr", "mr"]),
    ("tr", "invalid", &["mr"]),
    ("mm", "invalid", &["sh"]),
    ("aa", "invalid", &["ai", "as", "dm"]),
    ("as", "invalid", &["ai", "dm"]),
    ("ai", "invalid", &["dm"]),
    ("ro", "invalid", &["mo", "dm"]),
    ("mo", "invalid", &["dm"]),
    ("rv", "invalid", &["cm", "ar", "tr", "mr", "dm", "sh", "tt"]),
    ("dm", "deathmatch", &["cm", "tr", "mr", "sh", "rv", "rd", "cd", "sd", "tt", "mm"]),
    ("sh", "deathmatch", &["dm"]),
    (
        "cm",
        "captains",
        &[
            "tt", "sp", "ap", "rd", "cd", "ar", "sd", "mm", "tr", "dm", "mr", "aa", "ai", "as", "id", "np", "sc", "em", "du", "sh", "rv", "om", "nb",
            "nm", "nt", "mo", "ro",
        ],
    ),
    ("rd", "invalid", &["tt", "cd", "cm", "ap", "ar", "sd", "mm", "tr", "dm", "mr", "aa", "ai", "as", "sh", "rv", "ro", "mo"]),
    ("cd", "invalid", &["tt", "rd", "cm", "ap", "ar", "sd", "mm", "tr", "dm", "mr", "aa", "ai", "as", "sh", "rv", "ro", "mo"]),
    ("mr", "invalid", &["tt", "cm", "ap", "ar", "sd", "mm", "tr", "dm", "aa", "ai", "as", "sh", "rv", "ro", "mo"]),
    ("sd", "invalid", &["tt", "cm", "ap", "ar", "rd", "cd", "mm", "tr", "dm", "mr", "aa", "ai", "as", "sh", "rv", "ro", "mo"]),
    ("vr", "invalid", &["tt", "cm", "rd", "cd", "sd", "ar", "mm", "tr", "dm", "mr", "aa", "ai", "as", "sh", "rv", "ro", "mo"]),
    ("tt", "invalid", &["so", "vr", "cm", "rd", "cd", "sd", "ar", "mm", "tr", "dm", "mr", "aa", "ai", "as", "sh", "rv", "ro", "mo"]),
];

pub type Restriction = fn(&Game, &str) -> bool;
type Flags = BTreeSet<&'static str>;

pub struct State {
    seed: i64,
    flags: Flags,
    list: Vec<&'static str>,
    restriction: Option<Restriction>,
    announced: bool,
}

impl Default for State {
    fn default() -> State {
        State { seed: FIRST_SEED, flags: Flags::new(), list: Vec::new(), restriction: None, announced: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub owner: Option<u8>,
    pub hero: Option<String>,
}

fn known(code: &str) -> Option<&'static str> {
    NAMES.iter().find(|(short, _)| *short == code).map(|&(short, _)| short)
}

pub fn name(code: &str) -> Option<&'static str> {
    NAMES.iter().find(|(short, _)| *short == code).map(|&(_, long)| long)
}

pub fn supported(code: &str) -> bool {
    BUTTONS.contains(&code)
}

pub fn display(code: &str) -> &str {
    DISPLAY.iter().find(|(short, _)| *short == code).map_or(code, |&(_, shown)| shown)
}

pub fn melee(g: &Game, hero: &str) -> bool {
    g.unit_info(hero).is_some_and(|info| info.melee)
}

pub fn has(g: &Game, code: &str) -> bool {
    g.r.m.modes.flags.contains(code)
}

pub fn codes(g: &Game) -> Vec<String> {
    g.r.m.modes.list.iter().map(|&code| code.to_owned()).collect()
}

pub fn picks_free(g: &Game) -> bool {
    PICKED_FOR_THE_PLAYER.iter().any(|code| has(g, code))
}

pub fn restrict(g: &mut Game, rule: Option<Restriction>) {
    g.r.m.modes.restriction = rule;
}

pub fn reseed(g: &mut Game, n: i64) {
    g.r.m.modes.seed = FIRST_SEED + n * SEED_STEP;
}

pub fn rand(g: &mut Game, span: i64) -> i64 {
    let state = &mut g.r.m.modes;
    state.seed = state.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345).rem_euclid(1 << 31);
    (state.seed >> 16).rem_euclid(span.max(1))
}

fn conflict(flags: &Flags) -> Option<&'static str> {
    if flags.contains("x") && !flags.contains("cd") {
        return Some("invalid");
    }
    CONFLICTS.iter().find(|(code, _, others)| flags.contains(code) && others.iter().any(|other| flags.contains(other))).map(|&(_, why, _)| why)
}

pub fn compatible(codes: &[&str]) -> Option<&'static str> {
    conflict(&codes.iter().filter_map(|code| known(code)).collect::<Flags>())
}

pub fn set_codes(g: &mut Game, codes: &[&str]) -> Result<(), &'static str> {
    let mut flags = Flags::new();
    let mut list = Vec::with_capacity(codes.len());
    for code in codes {
        let code = known(code).ok_or("unknown")?;
        if !supported(code) {
            return Err("unsupported");
        }
        flags.insert(code);
        list.push(code);
    }
    if let Some(why) = conflict(&flags) {
        return Err(why);
    }
    g.r.m.modes.flags = flags;
    g.r.m.modes.list = list;
    Ok(())
}

pub fn toggle(g: &mut Game, code: &str) -> Result<(), &'static str> {
    let held = g.r.m.modes.list.clone();
    let mut wanted: Vec<&str> = held.iter().copied().filter(|&c| c != code).collect();
    if wanted.len() == held.len() {
        wanted.push(code);
    }
    set_codes(g, &wanted)
}

pub fn side_of_seat(index: usize) -> Option<u8> {
    match index {
        0 => None,
        i if i <= SEATS_PER_SIDE => Some(0),
        i if i <= 2 * SEATS_PER_SIDE => Some(1),
        _ => None,
    }
}

pub fn side_of_player(player: u8) -> Option<u8> {
    (usize::from(player) < 2 * SEATS_PER_SIDE).then_some(player % 2)
}

fn side_permits(hero: &str, side: Option<u8>) -> bool {
    hero_sides::side_of(hero).is_none_or(|wanted| side == Some(wanted))
}

pub fn allows(g: &Game, hero: &str, group: i64, melee: bool, side: Option<u8>) -> bool {
    let state = &g.r.m.modes;
    if state.restriction.is_some_and(|permits| !permits(g, hero)) {
        return false;
    }
    if state.list.iter().all(|&code| code == "ap") && !side_permits(hero, side) {
        return false;
    }
    let forbids = |code: &str, fits: bool| state.flags.contains(code) && !fits;
    !(forbids("aa", group == 2) || forbids("ai", group == 3) || forbids("as", group == 1) || forbids("ro", !melee) || forbids("mo", melee))
}

pub fn duplicates(g: &Game) -> bool {
    has(g, "du") || has(g, "sh")
}

pub fn respawn(g: &Game, secs: i64) -> i64 {
    if has(g, "fr") { secs.div_euclid(2) } else { secs }
}

fn pick(g: &mut Game, from: &[String]) -> String {
    let at = rand(g, from.len() as i64) as usize;
    from[at].clone()
}

pub fn assign(g: &mut Game, slots: &mut [Slot], host: u8, roster: &[String], group_of: impl Fn(&Game, &str) -> i64, melee_of: impl Fn(&Game, &str) -> bool) {
    let pool: Vec<String> = roster.iter().filter(|hero| allows(g, hero, group_of(g, hero), melee_of(g, hero), None)).cloned().collect();
    if pool.is_empty() {
        return;
    }
    if has(g, "sh") {
        let chosen = slots.iter().rev().find(|slot| slot.owner == Some(host) && slot.hero.is_some()).and_then(|slot| slot.hero.clone());
        let hero = chosen.unwrap_or_else(|| pick(g, &pool));
        for slot in slots.iter_mut().filter(|slot| slot.owner.is_some()) {
            slot.hero = Some(hero.clone());
        }
        return;
    }
    if !has(g, "ar") {
        return;
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for slot in slots.iter_mut().filter(|slot| slot.owner.is_some()) {
        let free: Vec<String> = pool.iter().filter(|hero| !used.contains(*hero)).cloned().collect();
        let hero = pick(g, if free.is_empty() { &pool } else { &free });
        used.insert(hero.clone());
        slot.hero = Some(hero);
    }
}

pub fn on_tick(g: &mut Game) {
    if g.r.m.modes.announced || g.ticks() < 1 {
        return;
    }
    g.r.m.modes.announced = true;
    let names: String = g.r.m.modes.list.iter().map(|&code| format!("{} ", display(code))).collect();
    if names.is_empty() {
        g.message(None, "Game mode automatically set to All Pick", DISPLAY_SECONDS);
    } else {
        g.message(None, &format!("Game mode: {names}"), DISPLAY_SECONDS);
    }
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::*;

    fn seats(count: u8) -> Vec<Slot> {
        (0..count).map(|owner| Slot { owner: Some(owner), hero: None }).collect()
    }

    fn anyone_but_sniper(_: &Game, hero: &str) -> bool {
        hero != "sniper"
    }

    fn names(all: &[&str]) -> Vec<String> {
        all.iter().map(|&hero| hero.to_owned()).collect()
    }

    #[test]
    fn unknown_unsupported_and_conflicting_modes_are_refused_and_leave_the_old_modes() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        assert_eq!(set_codes(&mut g, &["ap", "em"]), Ok(()));
        assert_eq!(set_codes(&mut g, &["zz"]), Err("unknown"));
        assert_eq!(set_codes(&mut g, &["dm"]), Err("unsupported"));
        assert_eq!(set_codes(&mut g, &["ar", "rd"]), Err("invalid"));
        assert_eq!(set_codes(&mut g, &["cm", "em"]), Err("captains"));
        assert_eq!(set_codes(&mut g, &["x"]), Err("invalid"));
        assert_eq!(codes(&g), ["ap", "em"]);
        assert_eq!(toggle(&mut g, "em"), Ok(()));
        assert_eq!(toggle(&mut g, "fr"), Ok(()));
        assert_eq!(codes(&g), ["ap", "fr"]);
        assert_eq!(respawn(&g, 45), 22);
    }

    #[test]
    fn a_pool_mode_admits_only_its_own_heroes() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        assert!(allows(&g, "axe", 1, true, Some(0)));
        set_codes(&mut g, &["aa", "ro"]).expect("agility and ranged go together");
        assert!(allows(&g, "sniper", 2, false, None));
        assert!(!allows(&g, "juggernaut", 2, true, None));
        assert!(!allows(&g, "lina", 3, false, None));
        restrict(&mut g, Some(anyone_but_sniper));
        assert!(!allows(&g, "sniper", 2, false, None));
    }

    #[test]
    fn all_random_gives_every_seat_a_different_hero_and_same_hero_gives_the_host_choice_to_all() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        let roster = names(&["axe", "lina", "sniper"]);
        set_codes(&mut g, &["ar"]).expect("all random");
        let mut slots = seats(3);
        assign(&mut g, &mut slots, 0, &roster, |_, _| 1, |_, _| true);
        let given: BTreeSet<String> = slots.iter().filter_map(|slot| slot.hero.clone()).collect();
        assert_eq!(given.len(), 3);
        set_codes(&mut g, &["sh"]).expect("same hero");
        slots[1].hero = Some("lina".to_owned());
        assign(&mut g, &mut slots, 1, &roster, |_, _| 1, |_, _| true);
        assert!(slots.iter().all(|slot| slot.hero.as_deref() == Some("lina")));
    }

    #[test]
    fn the_draw_follows_the_seed() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        let expected = ((12_345_i64 * 1_103_515_245 + 12_345) % (1 << 31)) >> 16;
        assert_eq!(rand(&mut g, 1 << 15), expected);
        reseed(&mut g, 0);
        assert_eq!(rand(&mut g, 1 << 15), expected);
        assert_eq!((side_of_player(4), side_of_player(5), side_of_player(10)), (Some(0), Some(1), None));
    }
}
