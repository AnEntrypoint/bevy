use super::game::{milli, Game, NEUTRAL};
use super::{heroes, stats, units};

const XP_RADIUS_MILLI: i64 = 20703;
const XP_FAR_KILLER_MILLI: i64 = 20312;
const XP_MAX_LEVEL: i64 = 25;
const HERO_BASE_XP: [i64; 5] = [100, 120, 140, 160, 180];
const PARTICIPANT_XP: [(i64, i64); 5] = [(20, 23), (15, 23), (10, 20), (7, 15), (5, 12)];

fn hero_base_xp(level: i64) -> i64 {
    usize::try_from(level - 1).ok().and_then(|at| HERO_BASE_XP.get(at).copied()).unwrap_or(100 * level - 320)
}

fn distance(g: &Game, a: usize, b: usize) -> f64 {
    let ((ax, ay), (bx, by)) = (g.position(a), g.position(b));
    let (dx, dy) = ((ax - bx) as f64, (ay - by) as f64);
    (dx * dx + dy * dy).sqrt()
}

fn heroes_near(g: &Game, victim: usize, keep: impl Fn(&Game, u8) -> bool) -> Vec<usize> {
    let (x, y) = g.position(victim);
    g.units_near(x, y, milli(XP_RADIUS_MILLI))
        .into_iter()
        .filter(|&u| u != victim && g.alive(u) && g.is_hero(u) && keep(g, g.owner(u)))
        .collect()
}

fn side_xp(g: &Game, everyone: &[usize], victim_player: u8, victim_side: bool) -> i64 {
    everyone.iter().filter(|&&hero| g.hostile(g.owner(hero), victim_player) != victim_side).map(|&hero| g.xp(hero)).sum()
}

fn award(g: &mut Game, recipients: &[usize], pool: i64) {
    let Some(share) = pool.checked_div(recipients.len() as i64) else { return };
    for &unit in recipients {
        if g.character_level(unit) < XP_MAX_LEVEL {
            g.cmd_add_xp(unit, share);
        }
    }
}

fn comeback_bonus(level: i64, victim_xp: i64, mine: i64, theirs: i64, row: (i64, i64)) -> i64 {
    let deficit = ((mine - theirs) as f64 / (mine + theirs).max(1) as f64).max(0.0);
    row.0 * level + (deficit * victim_xp as f64 * row.1 as f64 / 100.0 * 0.6).floor() as i64
}

fn share_hero(g: &mut Game, victim: usize, killer: usize, victim_player: u8, killer_player: u8) {
    let level = g.character_level(victim);
    let mut recipients = heroes_near(g, victim, |g, side| !g.hostile(side, killer_player));
    let far = milli(XP_FAR_KILLER_MILLI) as f64;
    if g.is_hero(killer) && !recipients.contains(&killer) && (g.alive(killer) || distance(g, killer, victim) > far) {
        recipients.push(killer);
    }
    if recipients.is_empty() {
        return;
    }
    let row = PARTICIPANT_XP[recipients.len().min(PARTICIPANT_XP.len()) - 1];
    let everyone = heroes::list(g);
    let (mine, theirs) = (side_xp(g, &everyone, victim_player, true), side_xp(g, &everyone, victim_player, false));
    let bonus = comeback_bonus(level, g.xp(victim), mine, theirs, row);
    let base = hero_base_xp(level);
    let share = base.div_euclid(recipients.len() as i64);
    for &unit in &recipients {
        g.cmd_add_xp(unit, share + bonus);
        stats::add(g, unit, "st_bonus_xp", bonus);
    }
    if let Some(owner) = units::hero_of(g, &everyone, killer_player) {
        if distance(g, owner, victim) > far {
            g.cmd_add_xp(owner, base);
        }
    }
}

pub fn share(g: &mut Game, victim: usize, killer: usize, victim_player: u8, killer_player: u8) {
    if killer_player != NEUTRAL && victim_player != NEUTRAL && !g.hostile(killer_player, victim_player) {
        if g.is_hero(victim) {
            return;
        }
        let pool = (g.xp_bounty(victim) * g.deny_xp_pct(victim)).div_euclid(100);
        if pool <= 0 {
            return;
        }
        let recipients = heroes_near(g, victim, |g, side| g.hostile(side, killer_player));
        award(g, &recipients, pool);
        return;
    }
    if g.is_hero(victim) {
        share_hero(g, victim, killer, victim_player, killer_player);
        return;
    }
    let mut pool = g.xp_bounty(victim);
    if pool <= 0 {
        return;
    }
    if g.is_summoned(victim) {
        pool /= 2;
    }
    let shared_by_all = victim_player == NEUTRAL && g.unit_kind(victim) != "roshan";
    let recipients = heroes_near(g, victim, |g, side| shared_by_all || !g.hostile(side, killer_player));
    award(g, &recipients, pool);
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_hero_is_worth_a_table_value_up_to_level_five_and_a_line_after_it() {
        assert_eq!([1, 3, 5, 6, 25].map(hero_base_xp), [100, 140, 180, 280, 2180]);
    }

    #[test]
    fn a_team_that_is_behind_earns_a_comeback_bonus() {
        assert_eq!(comeback_bonus(10, 5000, 1000, 9000, (20, 23)), 200);
        assert_eq!(comeback_bonus(10, 5000, 9000, 1000, (20, 23)), 752);
    }

    #[test]
    fn a_denied_hero_gives_nothing_and_a_killed_one_pays_its_killer() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (killer, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        share(g, victim, killer, 1, 1);
        assert_eq!(g.counter(killer, "st_bonus_xp"), 0);
        share(g, victim, killer, 1, 0);
        assert!(g.counter(killer, "st_bonus_xp") >= PARTICIPANT_XP[0].0);
    }
}
