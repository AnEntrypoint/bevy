use crate::engine::attributes::{deny_xp_pct, xp_bounty};
use crate::engine::bots::BotWorld;
use crate::engine::combat::targeting::hostile;
use crate::engine::timed_life::is_summoned;
use crate::engine::world::EngineWorld;

const NEUTRAL: u8 = 255;
const XP_RADIUS_MILLI: i64 = 20703;
const XP_FAR_KILLER_MILLI: i64 = 20312;
const XP_MAX_LEVEL: u32 = 25;
const HERO_BASE_XP: [i64; 5] = [100, 120, 140, 160, 180];
const PARTICIPANT_XP: [(i64, i64); 5] = [(20, 23), (15, 23), (10, 20), (7, 15), (5, 12)];

fn milli(v: i64) -> f64 {
    v as f64 * 65.536
}

fn dist(a: (i32, i32), b: (i32, i32)) -> f64 {
    let (dx, dy) = (f64::from(a.0) - f64::from(b.0), f64::from(a.1) - f64::from(b.1));
    (dx * dx + dy * dy).sqrt()
}

fn level(w: &EngineWorld, u: usize) -> u32 {
    let have = w.xp(u);
    w.xp_curve().iter().filter(|&&t| t <= have).count() as u32
}

fn hero_base(level: u32) -> i64 {
    match level {
        1..=5 => HERO_BASE_XP[level as usize - 1],
        _ => (100 * i64::from(level) - 320).max(0),
    }
}

fn near_heroes(w: &EngineWorld, victim: usize, keep: impl Fn(u8) -> bool) -> Vec<usize> {
    let centre = w.position(victim);
    let reach = milli(XP_RADIUS_MILLI);
    (0..w.n).filter(|&u| u != victim && w.alive(u) && w.is_hero(u) && keep(w.owner(u)) && dist(w.position(u), centre) <= reach).collect()
}

fn side_xp(w: &EngineWorld, victim_player: u8, victim_side: bool) -> i64 {
    (0..w.n).filter(|&u| w.is_hero(u) && hostile(w, w.owner(u), victim_player) != victim_side).map(|u| i64::from(w.xp(u))).sum()
}

fn award(w: &mut EngineWorld, recipients: &[usize], base: i64, bonus: i64, capped: bool) {
    if recipients.is_empty() {
        return;
    }
    let share = base / recipients.len() as i64;
    for &u in recipients {
        if !capped || level(w, u) < XP_MAX_LEVEL {
            w.add_xp(u, (share + bonus).max(0) as u32);
        }
    }
}

fn share_hero(w: &mut EngineWorld, victim: usize, killer: Option<usize>, victim_player: u8, killer_player: u8) {
    let lvl = level(w, victim);
    let mut recipients = near_heroes(w, victim, |p| !hostile(w, p, killer_player));
    if let Some(k) = killer {
        if w.is_hero(k) && !recipients.contains(&k) && (w.alive(k) || dist(w.position(k), w.position(victim)) > milli(XP_FAR_KILLER_MILLI)) {
            recipients.push(k);
        }
    }
    let n = recipients.len();
    if n == 0 {
        return;
    }
    let (row_a, row_b) = PARTICIPANT_XP[n.min(5) - 1];
    let mine = side_xp(w, victim_player, true);
    let theirs = side_xp(w, victim_player, false);
    let deficit = ((mine - theirs) as f64 / (mine + theirs).max(1) as f64).max(0.0);
    let bonus = row_a * i64::from(lvl) + (deficit * f64::from(w.xp(victim)) * row_b as f64 / 100.0 * 0.6).floor() as i64;
    let base = hero_base(lvl);
    award(w, &recipients, base, bonus, false);
    let owner_hero = (0..w.n).find(|&u| w.is_hero(u) && w.owner(u) == killer_player);
    if let Some(oh) = owner_hero {
        if dist(w.position(oh), w.position(victim)) > milli(XP_FAR_KILLER_MILLI) {
            w.add_xp(oh, base as u32);
        }
    }
}

pub fn on_death(w: &mut EngineWorld, victim: usize, killer: i32) {
    let victim_player = w.owner(victim);
    let killer_idx = usize::try_from(killer).ok().filter(|&k| k < w.n);
    let killer_player = killer_idx.map_or(NEUTRAL, |k| w.owner(k));
    let denied = killer_player != NEUTRAL && victim_player != NEUTRAL && !hostile(w, killer_player, victim_player);
    let victim_is_hero = w.is_hero(victim);
    if denied {
        if victim_is_hero {
            return;
        }
        let pool = i64::from(xp_bounty(&w.cat, w.type_of[victim] as u32)) * i64::from(deny_xp_pct(&w.cat, w.type_of[victim] as u32)) / 100;
        if pool <= 0 {
            return;
        }
        let recipients = near_heroes(w, victim, |p| hostile(w, p, killer_player));
        award(w, &recipients, pool, 0, true);
        return;
    }
    if victim_is_hero {
        share_hero(w, victim, killer_idx, victim_player, killer_player);
        return;
    }
    let mut pool = i64::from(xp_bounty(&w.cat, w.type_of[victim] as u32));
    if pool <= 0 {
        return;
    }
    if is_summoned(w, victim) {
        pool /= 2;
    }
    let recipients = near_heroes(w, victim, |p| victim_player == NEUTRAL || !hostile(w, p, killer_player));
    award(w, &recipients, pool, 0, true);
}
