use super::bounty::{self, Credit};
use super::game::{milli, Death, Game, NEUTRAL, TICKS};
use super::{aegis, announce, modes, stats, store};

const STREAK: &str = "kill_streak";
const FIRST_BLOOD: &str = "first_blood";
const CLAMP_EVERY: i64 = 8;
const EASY_PASSIVE_FACTOR: i64 = 2;
const KILLER_FAR_MILLI: i64 = 20312;
const ALL_RELIABLE: i64 = -1;

const GREED: &str = "alchemist_goblin_s_greed";
const GREED_WINDOW: i64 = 30 * TICKS;
const GREED_KILLS: [&str; 8] = [
    "greed_kill_0",
    "greed_kill_1",
    "greed_kill_2",
    "greed_kill_3",
    "greed_kill_4",
    "greed_kill_5",
    "greed_kill_6",
    "greed_kill_7",
];
const GREED_NEXT: &str = "greed_next";

struct AssistRow {
    base: f64,
    level: f64,
    worth: f64,
    lead: f64,
}

const ASSIST: [AssistRow; 5] = [
    AssistRow { base: 150.0, level: 8.0, worth: 0.0375, lead: 100.0 },
    AssistRow { base: 100.0, level: 7.0, worth: 0.0375, lead: 75.0 },
    AssistRow { base: 40.0, level: 6.0, worth: 0.0375, lead: 50.0 },
    AssistRow { base: 25.0, level: 4.0, worth: 0.03, lead: 35.0 },
    AssistRow { base: 20.0, level: 4.0, worth: 0.0225, lead: 25.0 },
];

const WEIGHTS: [&[f64]; 5] = [
    &[1.0],
    &[0.75, 1.25],
    &[0.75, 1.0, 1.25],
    &[0.75, 0.75, 1.25, 1.25],
    &[0.75, 0.75, 1.0, 1.25, 1.25],
];

struct Standing {
    unit: usize,
    team: i64,
    worth: i64,
}

pub fn owner_hero(g: &mut Game, killer: Option<usize>, killer_player: Option<u8>) -> Option<usize> {
    let unit = killer?;
    let Some(player) = killer_player else { return killer };
    if g.is_hero(unit) || !g.is_summoned(unit) {
        return killer;
    }
    bounty::hero_of(g, player).or(killer)
}

fn greed_rank(g: &Game, hero: usize) -> i64 {
    g.unit_abilities(hero).into_iter().find(|row| row.name == GREED).map_or(0, |row| g.skill_rank(hero, row.slot))
}

fn greed_stack(g: &Game, hero: usize, now: i64) -> i64 {
    GREED_KILLS
        .iter()
        .filter(|name| {
            let at = g.counter(hero, name);
            at > 0 && now - at < GREED_WINDOW
        })
        .count() as i64
}

fn greed_gold(stack: i64, rank: i64) -> i64 {
    (stack * 3 + rank * 2 + 4).min(4 + 8 * rank)
}

fn greed_count_kill(g: &mut Game, hero: usize, now: i64) {
    let slot = g.counter(hero, GREED_NEXT).rem_euclid(GREED_KILLS.len() as i64);
    g.set_counter(hero, GREED_KILLS[slot as usize], now);
    g.set_counter(hero, GREED_NEXT, slot + 1);
}

fn greed_on_kill(g: &mut Game, victim: usize, killer: Option<usize>, killer_player: Option<u8>, victim_player: u8) -> i64 {
    let Some(hero) = owner_hero(g, killer, killer_player) else { return 0 };
    let Some(player) = killer_player.filter(|&p| p != NEUTRAL) else { return 0 };
    if !g.is_hero(hero) || !g.hostile(player, victim_player) || g.is_structure(victim) {
        return 0;
    }
    let rank = greed_rank(g, hero);
    if rank <= 0 {
        return 0;
    }
    let now = g.ticks();
    let gold = greed_gold(greed_stack(g, hero, now), rank);
    greed_count_kill(g, hero, now);
    gold
}

fn standings(g: &mut Game) -> Vec<Standing> {
    bounty::heroes(g)
        .into_iter()
        .map(|unit| Standing { unit, team: g.team(g.owner(unit)), worth: store::net_worth(g, unit) })
        .collect()
}

fn team_worth(table: &[Standing], team: i64) -> i64 {
    table.iter().filter(|row| row.team == team).map(|row| row.worth).sum()
}

fn rank_in_team(g: &Game, table: &[Standing], hero: usize) -> usize {
    let (mine, team) = (store::net_worth(g, hero), g.team(g.owner(hero)));
    1 + table.iter().filter(|row| row.unit != hero && row.team == team && row.worth > mine).count()
}

pub fn assist_group(g: &Game, victim: usize, killer: Option<usize>, side: u8) -> Vec<usize> {
    let (x, y) = g.position(victim);
    let reach = milli(g.rule("assist_gold_radius_milli"));
    let mut out: Vec<usize> = g
        .units_near(x, y, reach)
        .into_iter()
        .filter(|&u| u != victim && g.is_hero(u) && g.alive(u) && !g.hostile(g.owner(u), side))
        .collect();
    if let Some(killer) = killer.filter(|&k| g.is_hero(k)) {
        if !out.contains(&killer) {
            let (kx, ky) = g.position(killer);
            let (dx, dy) = (kx - x, ky - y);
            let far = milli(KILLER_FAR_MILLI);
            if g.alive(killer) || dx * dx + dy * dy > far * far {
                out.push(killer);
            }
        }
    }
    out
}

fn pay(g: &mut Game, unit: usize, gold: i64, reliable: i64, at: usize) {
    let player = g.owner(unit);
    bounty::credit(g, &Credit { player, gold, reliable, at: Some(at), text: true });
}

fn assist_share(size: usize, level: i64, victim_worth: i64, victim_rank: usize, mine: i64, theirs: i64) -> i64 {
    let row = &ASSIST[size.clamp(1, ASSIST.len()) - 1];
    let ahead = (mine as f64 / (theirs + 1) as f64 - 1.0).max(0.0).min(1.0);
    let lead = (mine - theirs).max(0) as f64;
    let base = (row.base + row.level * level as f64 + row.worth * victim_worth as f64 * ahead + row.lead * (lead / 4000.0).min(1.0))
        * (1.2 - 0.1 * (victim_rank as f64 - 1.0));
    base.floor() as i64
}

fn pay_assists(g: &mut Game, victim: usize, victim_player: u8, killer: Option<usize>, side: u8) {
    let group = assist_group(g, victim, killer, side);
    let Some(&first) = group.first() else { return };
    let table = standings(g);
    let mine = team_worth(&table, g.team(victim_player));
    let theirs = team_worth(&table, g.team(g.owner(first)));
    let level = g.character_level(victim);
    let share = assist_share(group.len(), level, store::net_worth(g, victim), rank_in_team(g, &table, victim), mine, theirs);
    let mut ordered: Vec<(usize, usize)> = group.iter().map(|&unit| (rank_in_team(g, &table, unit), unit)).collect();
    ordered.sort_unstable();
    let weights = WEIGHTS[group.len().min(WEIGHTS.len()) - 1];
    for (at, (_, unit)) in ordered.into_iter().enumerate() {
        let gold = (share as f64 * weights.get(at).copied().unwrap_or(1.0)).floor() as i64;
        stats::add(g, unit, "st_bonus_gold", gold);
        pay(g, unit, gold, ALL_RELIABLE, victim);
    }
}

fn damagers_of(g: &Game, victim: usize, victim_player: u8) -> Vec<usize> {
    let window = g.rule("kill_window_s") * TICKS;
    let mut out: Vec<usize> = Vec::new();
    for hitter in g.recent_hitters(victim, window) {
        if g.is_hero(hitter) && g.hostile(g.owner(hitter), victim_player) && !out.contains(&hitter) {
            out.push(hitter);
        }
    }
    out
}

fn split_among(g: &mut Game, victim: usize, group: &[usize], gold: i64) {
    let each = gold.div_euclid(group.len().max(1) as i64);
    for &hero in group {
        pay(g, hero, each, each, victim);
    }
}

fn enemy_heroes(g: &mut Game, victim_player: u8) -> Vec<usize> {
    bounty::heroes(g).into_iter().filter(|&hero| g.hostile(g.owner(hero), victim_player)).collect()
}

fn first_blood_open(g: &mut Game) -> bool {
    bounty::heroes(g).into_iter().all(|hero| g.counter(hero, FIRST_BLOOD) == 0)
}

fn streak_bonus(g: &Game, streak: i64) -> i64 {
    if streak < g.rule("kill_streak_min") {
        return 0;
    }
    g.rule("kill_streak_gold") * (streak - g.rule("kill_streak_offset")).min(g.rule("kill_streak_cap"))
}

pub fn hero_died(g: &mut Game, victim: usize, killer: Option<usize>, killer_player: Option<u8>, victim_player: u8) {
    if aegis::reincarnating(g, victim) {
        return;
    }
    let killer = owner_hero(g, killer, killer_player);
    let ended = g.counter(victim, STREAK);
    let level = g.character_level(victim);
    let unreliable = (g.gold(victim_player) - bounty::reliable_gold(g, victim_player)).max(0);
    let loss = (g.rule("death_gold_loss_per_level") * level).min(unreliable);
    let rewarded = killer
        .filter(|&unit| unit != victim)
        .zip(killer_player.filter(|&player| player != NEUTRAL && g.hostile(player, victim_player)));
    if let Some((unit, player)) = rewarded {
        reward_kill(g, victim, unit, player, victim_player, level, ended);
    } else {
        announce::hero_unrewarded(g, victim, killer, killer_player, victim_player);
    }
    bounty::debit(g, victim_player, loss, Some(victim));
    stats::add(g, victim, "st_gold_lost", loss);
}

fn reward_kill(g: &mut Game, victim: usize, killer: usize, killer_player: u8, victim_player: u8, level: i64, ended: i64) {
    let greed = greed_on_kill(g, victim, Some(killer), Some(killer_player), victim_player);
    if greed > 0 {
        bounty::credit(g, &Credit { player: killer_player, gold: greed, reliable: 0, at: Some(killer), text: true });
    }
    let gold = g.rule("hero_kill_gold_base") + g.rule("hero_kill_gold_per_level") * level + streak_bonus(g, ended);
    let creep_kill = !g.is_hero(killer);
    let damagers = if creep_kill { damagers_of(g, victim, victim_player) } else { Vec::new() };
    let first_blood = first_blood_open(g) && (!creep_kill || !damagers.is_empty());
    if first_blood {
        g.set_counter(victim, FIRST_BLOOD, 1);
        if creep_kill {
            let split = g.rule("first_blood_split_gold");
            split_among(g, victim, &damagers, split);
        } else {
            let (reward, reliable) = (g.rule("first_blood_gold"), g.rule("first_blood_reliable_gold"));
            bounty::credit(g, &Credit { player: killer_player, gold: reward, reliable, at: Some(victim), text: true });
        }
    }
    let credited = if !creep_kill {
        Some(killer)
    } else if damagers.len() == 1 {
        Some(damagers[0])
    } else {
        None
    };
    if let Some(hero) = credited {
        pay(g, hero, gold, ALL_RELIABLE, victim);
        let streak = g.counter(hero, STREAK) + 1;
        g.set_counter(hero, STREAK, streak);
    } else {
        let group = if damagers.len() > 1 { damagers } else { enemy_heroes(g, victim_player) };
        if !group.is_empty() {
            split_among(g, victim, &group, gold);
        }
    }
    pay_assists(g, victim, victim_player, Some(killer), killer_player);
    g.set_counter(victim, STREAK, 0);
    let (x, y) = g.position(victim);
    let streak = credited.map_or(0, |hero| g.counter(hero, STREAK));
    let kill = announce::HeroKill { victim, victim_player, killer_player, credited, gold, ended, streak, first: first_blood, x, y };
    announce::hero_kill(g, &kill);
}

pub fn on_died(g: &mut Game, d: &Death) {
    if g.is_hero(d.victim) || aegis::reincarnating(g, d.victim) {
        return;
    }
    if d.killer.is_none() || d.killer == Some(d.victim) {
        return;
    }
    let Some(player) = d.killer_player.filter(|&p| p != NEUTRAL) else { return };
    if !g.hostile(player, d.victim_player) {
        return;
    }
    let gold = d.bounty + greed_on_kill(g, d.victim, d.killer, d.killer_player, d.victim_player);
    if gold > 0 && d.killer_attributed {
        bounty::credit(g, &Credit { player, gold, reliable: 0, at: Some(d.victim), text: true });
    }
}

fn passive_due(now: i64, gold: i64, period_ticks: i64) -> i64 {
    now * gold / period_ticks - (now - 1) * gold / period_ticks
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    let heroes = bounty::heroes(g);
    if now > 0 && !heroes.is_empty() {
        let factor = if modes::has(g, "em") { EASY_PASSIVE_FACTOR } else { 1 };
        let passive = g.rule("passive_gold_per_period") * factor;
        let due = passive_due(now, passive, (g.rule("passive_gold_period_s") * TICKS).max(1));
        if due > 0 {
            for &hero in &heroes {
                let player = g.owner(hero);
                g.cmd_add_gold(player, due);
                bounty::record_earned(g, Some(hero), due);
            }
        }
    }
    for &hero in &heroes {
        let wallet = g.unit_gold(hero);
        if wallet > 0 && g.alive(hero) {
            let player = g.owner(hero);
            g.cmd_add_unit_gold(hero, -wallet);
            g.cmd_add_gold(player, wallet);
            bounty::record_earned(g, Some(hero), wallet);
        }
    }
    if now % CLAMP_EVERY == 0 {
        bounty::clamp_reliable(g);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn greed_grows_with_each_kill_inside_its_window_and_stops_at_its_cap() {
        assert_eq!(greed_gold(0, 1), 6);
        assert_eq!(greed_gold(1, 1), 9);
        assert_eq!(greed_gold(8, 1), 12);
        assert_eq!(greed_gold(8, 4), 36);
    }

    #[test]
    fn passive_gold_adds_up_to_the_exact_amount_over_a_period() {
        let total: i64 = (1..=160).map(|now| passive_due(now, 7, 80)).sum();
        assert_eq!(total, 14);
    }

    #[test]
    fn a_kill_from_behind_pays_more_than_the_same_kill_from_ahead() {
        let behind = assist_share(1, 10, 8000, 1, 20000, 10000);
        let ahead = assist_share(1, 10, 8000, 1, 10000, 20000);
        assert_eq!(ahead, 276);
        assert!(behind > ahead);
        assert!(assist_share(5, 10, 8000, 1, 10000, 20000) < ahead);
    }

    #[test]
    fn a_hero_kill_ends_the_streak_of_the_victim_and_draws_first_blood_once() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (killer, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        g.set_counter(victim, STREAK, 4);
        hero_died(g, victim, Some(killer), Some(0), 1);
        assert_eq!((g.counter(killer, STREAK), g.counter(victim, STREAK)), (1, 0));
        assert_eq!(g.counter(victim, FIRST_BLOOD), 1);
        assert!(!first_blood_open(g));
        hero_died(g, killer, Some(victim), Some(1), 0);
        assert_eq!(g.counter(killer, FIRST_BLOOD), 0);
    }

    #[test]
    fn a_streak_pays_from_its_minimum_and_no_more_than_its_cap() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let least = g.rule("kill_streak_min");
        assert_eq!(streak_bonus(g, least - 1), 0);
        assert_eq!(streak_bonus(g, 1000), g.rule("kill_streak_gold") * g.rule("kill_streak_cap"));
    }
}
