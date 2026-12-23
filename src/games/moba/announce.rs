use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::hits::HitRecord;

use super::announce_sounds as sounds;
use super::bounty;
use super::game::{milli, Death, Game, NEUTRAL, PLAYERS, TICKS};
use super::pings::{self, Note};
use super::stats;
use super::ui_fill;

const SHOW_SECONDS: f64 = 10.0;
const MULTI_WINDOW: i64 = 18 * TICKS;
const MULTI_DELAY: i64 = TICKS * 3 / 2;
const SCAN_CHUNK: usize = 60;
const BUYBACK_WINDOW: i64 = 3;
const SEATS_PER_SIDE: usize = 5;
const TOP_STREAK: i64 = 10;
const SEAT_COLOUR: [[&str; SEATS_PER_SIDE]; 2] = [
    ["|c000042ff", "|c001ce6b9", "|c00540081", "|c00fffc01", "|c00ff8000"],
    ["|c00e55bb0", "|c00959697", "|c007ebff1", "|c00106246", "|c004e2a04"],
];
const TEAM_COLOUR: [&str; 2] = ["|c00ff0303", "|c0020c000"];
const TEAM_NAME: [&str; 2] = ["The Sentinel", "The Scourge"];
const ROSHAN_COLOUR: [&str; 2] = ["|c00ff0000", "|c00004000"];
const SIDE_NAME: [&str; 2] = ["Sentinel", "Scourge"];
pub(super) const BARRACKS: [&str; 4] = ["barracks_melee", "barracks_ranged", "barracks_melee_scourge", "barracks_ranged_scourge"];
const RUNES: [(&str, &str); 5] = [
    ("|c00afaf00", "Illusion"),
    ("|c00ff0000", "Haste"),
    ("|c000000ff", "Double Damage"),
    ("|c0000ff00", "Regeneration"),
    ("|c00652DC1", "Invisibility"),
];
const FIRST_TICK: i64 = 1;
const AEGIS_REMINDER: &str = "Roshan will reclaim Aegis of the Immortal in |c00ff0303 1 minute|r";

struct Shout {
    sound: &'static str,
    verb: &'static str,
    colour: &'static str,
    name: &'static str,
    end: &'static str,
}

const fn shout(sound: &'static str, verb: &'static str, colour: &'static str, name: &'static str, end: &'static str) -> Shout {
    Shout { sound, verb, colour, name, end }
}

static ENDED: [(&str, &str); 8] = [
    ("|c0000ff40", "killing spree"),
    ("|c00400080", "dominating"),
    ("|c00ff0080", "mega kill"),
    ("|c00ff8000", "unstoppable"),
    ("|c00808000", "wicked sick"),
    ("|c00ff80ff", "monster kill"),
    ("|c00ff0000", "GODLIKE"),
    ("|c00ff8000", "beyond GODLIKE"),
];
static STREAK: [Shout; 8] = [
    shout("killing_spree", " is on a ", "|c0000ff40", "killing spree", "!"),
    shout("dominating", " is ", "|c00400080", "dominating", "!"),
    shout("megakill", " has a ", "|c00ff0080", "mega kill", "!"),
    shout("unstoppable", " is ", "|c00ff8000", "unstoppable", "!!"),
    shout("wickedsick", " is ", "|c00808000", "wicked sick", "!!"),
    shout("monsterkill", " has a ", "|c00ff80ff", "monster kill", "!!"),
    shout("godlike", " is ", "|c00ff0000", "GODLIKE", "!!!"),
    shout("holyshit", " is ", "|c00ff8000", "beyond GODLIKE", ". Someone KILL HIM!!!!!!"),
];
static MULTI: [Shout; 4] = [
    shout("double_kill", " just got a ", "|c000000ff", "Double Kill", "!"),
    shout("triple_kill", " just got a ", "|c0000ff40", "Triple Kill", "!!!"),
    shout("ultrakill", " just got a ", "|c0000ffff", "Ultra Kill", "!!!"),
    shout("rampage", " is on a ", "|c0000aaff", "Rampage", "!!!"),
];

struct Later {
    at: i64,
    text: String,
    sound: Option<&'static str>,
}

#[derive(Default)]
pub struct State {
    pending: Vec<Later>,
    rax: [BTreeSet<usize>; 2],
    rax_announced: [bool; 2],
    scan_next: usize,
    was_dead: BTreeSet<usize>,
    bought_at: BTreeMap<usize, i64>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { pending: _, rax: _, rax_announced: _, scan_next: _, was_dead, bought_at } = self;
        was_dead.remove(&unit);
        bought_at.remove(&unit);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HeroKill {
    pub victim: usize,
    pub victim_player: u8,
    pub killer_player: u8,
    pub credited: Option<usize>,
    pub gold: i64,
    pub ended: i64,
    pub streak: i64,
    pub first: bool,
    pub x: i64,
    pub y: i64,
}

fn side_of(g: &Game, p: u8) -> usize {
    usize::from(g.team(p) != g.team(0))
}

fn seat_colour(g: &Game, p: u8) -> &'static str {
    let side = side_of(g, p);
    let before = (0..p).filter(|&q| g.seat_start(q).is_some() && side_of(g, q) == side).count();
    SEAT_COLOUR[side][before.min(SEATS_PER_SIDE - 1)]
}

fn team_tag(side: usize) -> String {
    format!("{}{}|r", TEAM_COLOUR[side], TEAM_NAME[side])
}

pub fn tag(g: &Game, player: impl Into<Option<u8>>) -> String {
    let p = player.into().unwrap_or(NEUTRAL);
    if g.seat_start(p).is_some() {
        return format!("{}{}|r", seat_colour(g, p), g.player_name(p));
    }
    team_tag(if p == NEUTRAL { 0 } else { side_of(g, p) })
}

fn hero_tag(g: &Game, hero: usize) -> String {
    tag(g, Some(g.owner(hero)))
}

fn later(g: &mut Game, ticks: i64, text: String, sound: Option<&'static str>) {
    let at = g.ticks() + ticks;
    g.r.m.announce.pending.push(Later { at, text, sound });
}

fn allies(g: &Game, of_player: u8) -> Vec<u8> {
    (0..PLAYERS).filter(|&p| g.seat_start(p).is_some() && p != of_player && !g.hostile(p, of_player)).collect()
}

fn say_allies(g: &mut Game, of_player: u8, text: &str, seconds: f64) {
    for p in allies(g, of_player) {
        g.message(Some(p), text, seconds);
    }
}

fn sound_allies(g: &mut Game, of_player: u8, event: &str) {
    for p in allies(g, of_player) {
        sounds::play(g, event, Some(p));
    }
}

fn ping(g: &mut Game, of_player: u8, unit: usize, seconds: i64, colour: &str, with_owner: bool) {
    let (x, y) = g.position(unit);
    let note = Note { seconds, colour: colour.to_owned(), ..Note::default() };
    pings::to_allies(g, of_player, with_owner, x, y, &note);
}

fn gold_text(gold: i64) -> String {
    format!("|c00FFDC00{gold}|r")
}

fn streak_row(n: i64) -> usize {
    usize::try_from(n.min(TOP_STREAK) - 3).unwrap_or(0)
}

fn shouted(who: &str, row: &Shout) -> String {
    format!("{who}{}{}{}|r{}", row.verb, row.colour, row.name, row.end)
}

fn assist_text(g: &Game, x: i64, y: i64, killer: usize, killer_player: u8) -> String {
    let radius = milli(g.rule("assist_gold_radius_milli"));
    let names: Vec<String> = g
        .units_near(x, y, radius)
        .into_iter()
        .filter(|&u| u != killer && g.is_hero(u) && g.alive(u) && !g.hostile(g.owner(u), killer_player))
        .map(|u| hero_tag(g, u))
        .collect();
    if names.is_empty() {
        return String::new();
    }
    format!(" Assist: {}", names.join("/"))
}

pub fn hero_kill(g: &mut Game, t: &HeroKill) {
    let victim = tag(g, Some(t.victim_player));
    let gold = gold_text(t.gold);
    let team = team_tag(side_of(g, t.killer_player));
    let Some(hero) = t.credited else {
        later(g, 0, format!("{team}  pwned  {victim}'s head!! {gold} gold is split."), None);
        if t.first {
            later(g, 0, format!("{team} just drew |c00ff0303first blood!|r (+150 gold is split)"), Some("first_blood"));
        }
        return;
    };
    let killer = hero_tag(g, hero);
    let line = if t.ended >= 3 {
        let (colour, name) = ENDED[streak_row(t.ended)];
        format!("{killer} has just ended {victim}'s {colour}{name}|r streak for {gold} gold!!")
    } else {
        format!("{killer} pwned  {victim}'s head! for {gold} gold!!")
    };
    let assists = assist_text(g, t.x, t.y, hero, t.killer_player);
    later(g, 0, line + &assists, None);
    if t.first {
        later(g, 0, format!("{killer} just drew |c00ff0303first blood!|r (+150 gold!)"), Some("first_blood"));
    }
    stats::peak(g, hero, "st_streak", t.streak);
    stats::add(g, hero, "st_kill_gold", t.gold);
    if t.streak > 2 {
        let row = &STREAK[streak_row(t.streak)];
        later(g, 0, shouted(&killer, row), Some(row.sound));
    }
    let now = g.ticks();
    let held = if g.counter(hero, "ann_multi_due") < now { 0 } else { g.counter(hero, "ann_multi") };
    let chain = held + 1;
    g.set_counter(hero, "ann_multi", chain);
    stats::multi(g, hero, chain);
    g.set_counter(hero, "ann_multi_due", now + MULTI_WINDOW);
    if let Some(row) = usize::try_from(chain.min(5) - 2).ok().and_then(|at| MULTI.get(at)) {
        later(g, MULTI_DELAY, shouted(&killer, row), Some(row.sound));
    }
}

pub fn hero_unrewarded(g: &mut Game, victim: usize, killer: Option<usize>, killer_player: Option<u8>, victim_player: u8) {
    let name = tag(g, Some(victim_player));
    let by_other = killer.filter(|&k| k != victim).zip(killer_player.filter(|&p| p != victim_player));
    let text = match by_other {
        None => format!("{name} has killed himself!"),
        Some((k, NEUTRAL)) if g.unit_kind(k) == "roshan" => format!("{name} has been killed by Roshan"),
        Some((_, NEUTRAL)) => format!("{name} has been killed by Neutral Creeps"),
        Some((_, p)) if !g.hostile(p, victim_player) => format!("{name} has been killed by his teammate {}!", tag(g, Some(p))),
        Some(_) => return,
    };
    later(g, 0, text, None);
}

fn scan_barracks(g: &mut Game) {
    let first = g.r.m.announce.scan_next;
    let last = (first + SCAN_CHUNK).min(g.unit_count());
    if first >= last {
        return;
    }
    for unit in first..last {
        if BARRACKS.contains(&g.unit_kind(unit).as_str()) {
            let side = side_of(g, g.owner(unit));
            g.r.m.announce.rax[side].insert(unit);
        }
    }
    g.r.m.announce.scan_next = last;
}

fn barracks_stand(g: &Game, side: usize) -> bool {
    g.r.m.announce.rax[side].iter().any(|&unit| g.alive(unit))
}

fn structure_died(g: &mut Game, kind: &str, d: &Death) {
    if stats::is_tower(kind) {
        let Some(by) = d.killer_player else { return };
        let who = tag(g, d.killer_player);
        if g.hostile(by, d.victim_player) {
            later(g, 0, format!("{who} has destroyed a tower."), Some("tower_destroyed"));
        } else {
            later(g, 0, format!("{who} has denied a tower."), Some("tower_denied"));
        }
    } else if BARRACKS.contains(&kind) {
        let side = side_of(g, d.victim_player);
        if g.r.m.announce.rax_announced[side] || barracks_stand(g, side) {
            return;
        }
        g.r.m.announce.rax_announced[side] = true;
        let (lost, won) = (SIDE_NAME[side], SIDE_NAME[1 - side]);
        let text = format!("The {won} has destroyed all of the {lost}'s unit producing structures. The {won} now has Mega Creeps.");
        later(g, 0, text, Some("barracks_destroyed"));
    } else if kind.starts_with("courier") {
        let owner = match g.seat_start(d.victim_player) {
            Some(_) => g.player_name(d.victim_player),
            None => TEAM_NAME[side_of(g, d.victim_player)].to_owned(),
        };
        let by = if d.killer_player.is_some() { tag(g, d.killer_player) } else { String::new() };
        later(g, 0, format!("{owner}'s courier has been killed by {by}"), Some("courier_killed"));
        ping(g, d.victim_player, d.victim, 6, "#ff0000", true);
    } else if kind == "roshan" {
        let Some(by) = d.killer_player.filter(|&p| p < PLAYERS) else { return };
        let side = side_of(g, by);
        let (colour, name) = (ROSHAN_COLOUR[side], SIDE_NAME[side]);
        let text = format!("Roshan has been slain by the {colour}{name}|r! Each {name} player receives 200 bonus gold.");
        later(g, 0, text, Some("roshan_slain"));
    }
}

pub fn aegis_acquired(g: &mut Game, hero: usize) {
    let text = format!("{} has acquired Aegis of the Immortal", hero_tag(g, hero));
    later(g, 0, text, Some("aegis_acquired"));
}

pub fn aegis_reminder(g: &mut Game, holder: Option<usize>) {
    let Some(holder) = holder else { return };
    let p = g.owner(holder);
    g.message(Some(p), AEGIS_REMINDER, 7.0);
    say_allies(g, p, AEGIS_REMINDER, 7.0);
}

pub fn rune(g: &mut Game, hero: usize, kind: i64) {
    let Some((colour, name)) = usize::try_from(kind - 1).ok().and_then(|i| RUNES.get(i)) else { return };
    let p = g.owner(hero);
    let text = format!("{}{}|r has acquired a |r {colour}{name}|r rune", seat_colour(g, p), ui_fill::hero_name(g.r.pack, &g.unit_kind(hero)));
    say_allies(g, p, &text, 2.0);
    sound_allies(g, p, "rune");
}

fn purchase_row(item: &str) -> Option<(&'static str, f64, bool)> {
    Some(match item {
        "courier" => ("has purchased a courier.", 20.0, true),
        "flying_courier" => ("has purchased a flying courier.", 20.0, true),
        "dust" => ("has purchased Dust of Appearance", 4.0, false),
        "ward_observer" => ("has purchased Observer Wards", 4.0, true),
        "ward_sentry" => ("has purchased Sentry Wards", 4.0, true),
        "urn_of_shadows" => ("has purchased Urn of Shadows", 4.0, true),
        "gem" => ("has purchased Gem of True Sight", 4.0, true),
        "smoke_of_deceit" => ("has purchased Smoke of Deceit", 4.0, true),
        _ => return None,
    })
}

pub fn purchase(g: &mut Game, hero: usize, item: &str) {
    stats::purchased(g, hero, item);
    let p = g.owner(hero);
    sounds::sound(g, "ui_buy", Some(p));
    let Some((what, seconds, pinged)) = purchase_row(item) else { return };
    let text = format!("{} |c00ffff00{what}|r", tag(g, Some(p)));
    g.message(Some(p), &text, seconds);
    say_allies(g, p, &text, seconds);
    if item == "courier" || item == "flying_courier" {
        sound_allies(g, p, "courier_purchased");
    }
    if pinged {
        ping(g, p, hero, 3, "#ffffff", true);
    }
}

fn show_due(g: &mut Game) {
    if g.r.m.announce.pending.is_empty() {
        return;
    }
    let now = g.ticks();
    let (due, keep): (Vec<Later>, Vec<Later>) = std::mem::take(&mut g.r.m.announce.pending).into_iter().partition(|m| m.at <= now);
    g.r.m.announce.pending = keep;
    for m in due {
        g.message(None, &m.text, SHOW_SECONDS);
        if let Some(event) = m.sound {
            sounds::play(g, event, None);
        }
    }
}

fn revived(g: &mut Game, hero: usize, now: i64) {
    let p = g.owner(hero);
    let bought = g.r.m.announce.bought_at.get(&hero).is_some_and(|&at| now - at <= BUYBACK_WINDOW);
    if !bought {
        g.message(Some(p), " ", 1.0);
        g.message(Some(p), "|c006699CCYour hero has respawned|r", 1.0);
        sounds::play(g, "respawn", Some(p));
        g.message(Some(p), " ", 1.0);
        return;
    }
    g.r.m.announce.bought_at.remove(&hero);
    let text = format!("{}|c00ff0000 has revived (buy back)", hero_tag(g, hero));
    for q in (0..PLAYERS).filter(|&q| q != p) {
        if g.seat_start(q).is_some() {
            g.message(Some(q), " ", 15.0);
            g.message(Some(q), &text, 15.0);
            g.message(Some(q), " ", 15.0);
            sounds::play(g, "buyback", Some(q));
        }
    }
}

fn watch_revivals(g: &mut Game) {
    let now = g.ticks();
    for hero in bounty::heroes(g) {
        if !g.alive(hero) {
            g.r.m.announce.was_dead.insert(hero);
        } else if g.r.m.announce.was_dead.remove(&hero) {
            revived(g, hero, now);
        }
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    if g.is_hero(d.victim) {
        sounds::death(g, d.victim);
        return;
    }
    let kind = g.unit_kind(d.victim);
    structure_died(g, &kind, d);
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    sounds::hit(g, hit.attacker, hit.victim as usize);
}

pub fn on_spawned(g: &mut Game, unit: usize) {
    let kind = g.unit_kind(unit);
    if kind == "observer_ward" || kind == "sentry_ward" {
        let owner = g.owner(unit);
        ping(g, owner, unit, 3, "#ffffff", false);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability == "buyback" {
        let now = g.ticks();
        g.r.m.announce.bought_at.insert(caster, now);
    }
    sounds::cast(g, caster, ability);
}

pub fn on_tick(g: &mut Game) {
    if g.ticks() == FIRST_TICK {
        sounds::play(g, "horn", None);
    }
    scan_barracks(g);
    show_due(g);
    watch_revivals(g);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::stats::fixture;

    fn said(g: &mut Game) -> Vec<String> {
        std::mem::take(&mut g.r.out)
            .into_iter()
            .filter_map(|out| match out {
                Out::Message { to: None, text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    fn kill(killer: usize, victim: usize, streak: i64, ended: i64, first: bool) -> HeroKill {
        HeroKill { victim, victim_player: 1, killer_player: 0, credited: Some(killer), gold: 250, ended, streak, first, x: 0, y: 0 }
    }

    #[test]
    fn a_kill_names_both_players_the_gold_and_first_blood() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (killer, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        hero_kill(g, &kill(killer, victim, 1, 0, true));
        show_due(g);
        let (own, other) = (tag(g, 0u8), tag(g, 1u8));
        assert_eq!(own, "|c000042ffPlayer 1|r");
        assert_eq!(
            said(g),
            [
                format!("{own} pwned  {other}'s head! for |c00FFDC00250|r gold!!"),
                format!("{own} just drew |c00ff0303first blood!|r (+150 gold!)"),
            ]
        );
        assert_eq!((g.counter(killer, "st_kill_gold"), g.counter(killer, "ann_multi")), (250, 1));
    }

    #[test]
    fn a_second_kill_inside_the_window_is_a_double_kill_said_after_a_delay() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (killer, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        hero_kill(g, &kill(killer, victim, 2, 0, false));
        hero_kill(g, &kill(killer, victim, 3, 0, false));
        show_due(g);
        let first = said(g);
        assert!(first.iter().any(|t| t.contains(" is on a |c0000ff40killing spree|r!")), "{first:?}");
        assert!(!first.iter().any(|t| t.contains("Double Kill")));
        assert_eq!(g.r.m.announce.pending.iter().map(|m| m.sound).collect::<Vec<_>>(), [Some("double_kill")]);
        assert_eq!((g.counter(killer, "st_multi2"), g.counter(killer, "st_streak")), (1, 3));
    }

    #[test]
    fn a_kill_without_a_credited_hero_is_split_by_the_team() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let victim = fixture::hero(g, 1);
        hero_kill(g, &HeroKill { credited: None, ..kill(victim, victim, 0, 0, false) });
        show_due(g);
        assert_eq!(said(g), [format!("|c00ff0303The Sentinel|r  pwned  {}'s head!! |c00FFDC00250|r gold is split.", tag(g, 1u8))]);
    }

    #[test]
    fn mega_creeps_are_announced_when_the_last_barracks_of_a_side_falls() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        while g.r.m.announce.scan_next < g.unit_count() {
            scan_barracks(g);
        }
        let side = side_of(g, 1);
        let standing: Vec<usize> = g.r.m.announce.rax[side].iter().copied().collect();
        let (last, rest) = standing.split_last().expect("barracks on the map");
        let d = fixture::death(g, *last, None);
        on_died(g, &d);
        assert!(g.r.m.announce.pending.is_empty());
        for &unit in rest.iter().chain([last]) {
            g.w.remove_unit(unit);
        }
        on_died(g, &d);
        on_died(g, &d);
        show_due(g);
        let heard = said(g);
        assert_eq!(heard.len(), 1);
        assert!(heard[0].ends_with("The Sentinel now has Mega Creeps."), "{heard:?}");
    }

    #[test]
    fn the_horn_sounds_once_when_the_match_starts() {
        let (mut w, mut r) = fixture::world(&[0]);
        let horns = |r: &mut crate::games::moba::rules::MobaRules| std::mem::take(&mut r.out).iter().filter(|out| matches!(out, Out::Sound { name, .. } if name == "horn")).count();
        w.ticks = 0;
        let mut heard = Vec::new();
        for _ in 0..3 {
            w.ticks += 1;
            on_tick(&mut Game { w: &mut w, r: &mut r });
            heard.push(horns(&mut r));
        }
        assert_eq!(heard, [1, 0, 0]);
    }

    #[test]
    fn a_buyback_is_told_to_the_others_and_a_respawn_to_the_player() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let now = g.ticks();
        revived(g, hero, now);
        assert!(g.r.out.iter().all(|o| !matches!(o, Out::Message { to, .. } if *to != Some(0))));
        g.r.out.clear();
        on_cast(g, hero, "buyback");
        g.r.out.clear();
        revived(g, hero, now);
        assert!(!g.r.out.is_empty() && g.r.out.iter().all(|o| !matches!(o, Out::Message { to: Some(0), .. })));
    }
}
