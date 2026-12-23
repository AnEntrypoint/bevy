use std::collections::BTreeSet;

use super::action::RuleAction;
use super::game::{milli, Death, Game, TICKS};
use super::{aegis, bounty, hero_stats, kill_gold, modes, recap, respawn, respawn_terms, stats, xp_share};

const BUYBACK_READY: &str = "buyback_ready";
const RESPAWN_DUE: &str = "respawn_due";
const RESPAWN_EXTRA: &str = "respawn_extra";
const RESPAWN_CARRIED: &str = "respawn_carried";
const PENALTY_UNTIL: &str = "buyback_penalty_until";
const BUYBACK_ABILITY: &str = "buyback";

const BUYBACK_SHOP: [[(i64, i64); 5]; 2] = [
    [(46000, 275125), (46000, 272344), (46000, 269563), (46000, 266000), (46000, 263000)],
    [(273000, 63000), (273000, 66000), (273000, 69000), (273000, 72000), (272000, 75000)],
];

#[derive(Default)]
pub struct State {
    ids: Vec<usize>,
    counted: Option<usize>,
    pub fallen: BTreeSet<usize>,
    pub stats: hero_stats::State,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { ids, counted: _, fallen, stats } = self;
        fallen.remove(&unit);
        ids.retain(|&hero| hero != unit);
        stats.forget_unit(unit);
    }
}

pub fn list(g: &mut Game) -> Vec<usize> {
    let made = g.units_made();
    if g.r.m.heroes.counted != Some(made) {
        let ids: Vec<usize> = (0..g.unit_count()).filter(|&unit| g.is_hero(unit)).collect();
        g.r.m.heroes.ids = ids;
        g.r.m.heroes.counted = Some(made);
    }
    g.r.m.heroes.ids.clone()
}

fn buyback_shop(g: &Game, unit: usize) -> Option<(i64, i64)> {
    let player = g.owner(unit);
    let team = usize::try_from(g.team(player)).ok()?;
    let &(x, y) = BUYBACK_SHOP.get(team)?.get(usize::from(player / 2))?;
    Some((milli(x), milli(y)))
}

fn credit_assists(g: &mut Game, victim: usize, killer: usize, killer_player: Option<u8>) {
    g.take_recent_hitters(victim, 0);
    let Some(side) = killer_player else { return };
    for hero in kill_gold::assist_group(g, victim, Some(killer), side) {
        if hero != killer {
            g.add_credit(hero, 1);
        }
    }
}

fn buyback_cost(g: &Game, unit: usize) -> i64 {
    let minutes = g.ticks() / (60 * TICKS);
    let level = g.level_of(unit);
    let points = g.rule("buyback_base") * 10 + g.rule("buyback_level_sq_x10") * level * level + g.rule("buyback_per_minute") * 10 * minutes;
    let index = points.div_euclid((g.rule("buyback_index_div") * 10).max(1)).min(g.rule("buyback_index_max")).max(0);
    g.rule("buyback_step_gold") * (1 + index)
}

fn pay_kill(g: &mut Game, d: &Death) {
    let unit = d.victim;
    let victim_is_hero = g.is_hero(unit);
    if victim_is_hero {
        bounty::open_window(g);
        kill_gold::hero_died(g, unit, d.killer, d.killer_player, d.victim_player);
        let flow = bounty::close_window(g);
        if !aegis::reincarnating(g, unit) {
            let owner = kill_gold::owner_hero(g, d.killer, d.killer_player);
            recap::hero_died(g, unit, owner, d.killer_player, d.victim_player, &flow);
        }
    }
    let Some(killer) = d.killer.filter(|&killer| killer != unit) else { return };
    if aegis::reincarnating(g, unit) {
        return;
    }
    let credit = if victim_is_hero { kill_gold::owner_hero(g, d.killer, d.killer_player).unwrap_or(killer) } else { killer };
    if !g.alive(credit) {
        g.take_recent_hitters(unit, 0);
        return;
    }
    let killer_player = d.killer_player.unwrap_or_else(|| g.owner(killer));
    if g.is_hero(credit) && g.hostile(killer_player, d.victim_player) {
        g.add_kill(credit, 1);
    }
    if victim_is_hero {
        credit_assists(g, unit, killer, d.killer_player);
    }
    xp_share::share(g, unit, credit, d.victim_player, killer_player);
}

fn buy_back_unit(g: &mut Game, unit: usize, ticks: i64) {
    if !g.is_hero(unit) || !g.is_fallen(unit) || respawn_terms::buyback_barred(g, unit) || g.counter(unit, BUYBACK_READY) > ticks {
        return;
    }
    let cost = buyback_cost(g, unit);
    let player = g.owner(unit);
    if g.gold(player) < cost {
        return;
    }
    g.cmd_add_gold(player, -cost);
    bounty::spend_reliable(g, player, cost);
    let revived = match buyback_shop(g, unit) {
        Some((x, y)) => g.revive_at(unit, x, y),
        None => false,
    };
    if !revived {
        g.cmd_set_respawn(unit, Some(0));
    }
    let now = g.ticks();
    let remaining = (g.counter(unit, RESPAWN_DUE) - now).max(0);
    let carried = g.counter(unit, RESPAWN_CARRIED);
    g.set_counter(unit, RESPAWN_EXTRA, carried + remaining / (4 * TICKS));
    g.set_counter(unit, PENALTY_UNTIL, now + remaining);
    let cooldown = g.rule("buyback_cooldown_s") * TICKS;
    g.set_counter(unit, BUYBACK_READY, ticks + cooldown);
}

pub fn seat_pick(g: &mut Game, player: u8, hero_kind: &str) -> Option<usize> {
    if g.units(Some(player)).into_iter().any(|unit| g.is_hero(unit)) {
        return None;
    }
    let (x, y) = g.seat_start(player)?;
    let unit = g.spawn(player, hero_kind, x, y)?;
    g.enroll(unit, x, y);
    Some(unit)
}

pub fn buyback(g: &mut Game, player: u8) {
    if let Some(unit) = bounty::hero_of(g, player) {
        let now = g.ticks();
        buy_back_unit(g, unit, now);
    }
}

pub fn respawn_left(g: &Game, unit: usize) -> i64 {
    (g.counter(unit, RESPAWN_DUE) - g.ticks()).max(0)
}

pub fn buyback_quote(g: &Game, unit: usize) -> (i64, i64) {
    (buyback_cost(g, unit), (g.counter(unit, BUYBACK_READY) - g.ticks()).max(0))
}

pub fn on_died(g: &mut Game, d: &Death) {
    pay_kill(g, d);
    respawn_terms::died(g, d.victim, d.killer);
}

pub fn on_unit_died(g: &mut Game, unit: usize) -> Option<Option<u32>> {
    if !g.is_hero(unit) {
        return None;
    }
    g.r.m.heroes.fallen.insert(unit);
    if aegis::reincarnating(g, unit) {
        return Some(None);
    }
    let carried = g.counter(unit, RESPAWN_EXTRA);
    g.set_counter(unit, RESPAWN_CARRIED, carried);
    g.set_counter(unit, RESPAWN_EXTRA, 0);
    let level = g.level_of(unit) + 1;
    let base = (respawn::hero(g, level) - respawn_terms::cut(g, unit)).max(0);
    let secs = modes::respawn(g, base) + carried + respawn_terms::added(g, unit);
    let due = g.ticks() + secs * TICKS;
    g.set_counter(unit, RESPAWN_DUE, due);
    stats::add(g, unit, "st_time_dead", secs);
    Some(Some(u32::try_from(secs).unwrap_or(0)))
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    respawn_terms::cast(g, caster, ability);
    if ability == BUYBACK_ABILITY {
        let now = g.ticks();
        buy_back_unit(g, caster, now);
    }
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    if let RuleAction::Buyback = action {
        buyback(g, player);
    }
}

pub fn on_tick(g: &mut Game) {
    for unit in list(g) {
        if g.alive(unit) {
            hero_stats::refresh(g, unit);
            respawn_terms::trickle(g, unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::spell::{S_ATTACK_SPEED, S_DAMAGE};

    use super::super::dispatch::apply_queued;
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_dead_hero_is_due_after_its_level_time_and_its_carried_time_is_spent() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        g.set_counter(hero, RESPAWN_EXTRA, 7);
        let base = respawn::hero(g, g.level_of(hero) + 1);
        let delay = on_unit_died(g, hero).flatten().expect("a hero returns");
        assert!(i64::from(delay) >= base);
        assert_eq!((g.counter(hero, RESPAWN_EXTRA), g.counter(hero, RESPAWN_CARRIED)), (0, 7));
        assert_eq!(respawn_left(g, hero), i64::from(delay) * TICKS);
    }

    #[test]
    fn a_revived_hero_has_the_health_mana_and_damage_it_had_before_it_died() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let strengths = |g: &Game| (g.max_hp(hero), g.max_mana(hero), g.stat_value(hero, S_DAMAGE), g.stat_value(hero, S_ATTACK_SPEED));
        let bare = strengths(g);
        hero_stats::refresh(g, hero);
        apply_queued(g);
        let grown = strengths(g);
        assert!(grown.0 > bare.0, "strength adds health: {bare:?} to {grown:?}");
        let (x, y) = g.position(hero);
        for life in 1..=2 {
            g.w.hp[hero] = 0;
            g.w.alive[hero] = 0;
            assert!(on_unit_died(g, hero).is_some());
            assert!(g.revive_at(hero, x, y), "the hero returns");
            hero_stats::refresh(g, hero);
            apply_queued(g);
            assert_eq!(strengths(g), grown, "after death {life}");
            assert_eq!(g.hp(hero), g.max_hp(hero));
        }
    }

    #[test]
    fn only_heroes_get_a_respawn_from_this_rule() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let (x, y) = g.position(hero);
        let creep = g.spawn(0, "creep", x, y).expect("a creep");
        assert_eq!(on_unit_died(g, creep), None);
    }

    #[test]
    fn a_living_hero_cannot_buy_back_and_the_price_rises_with_its_level_and_the_clock() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        buyback(g, 0);
        assert_eq!(g.counter(hero, BUYBACK_READY), 0);
        let (early, wait) = buyback_quote(g, hero);
        assert_eq!(wait, 0);
        g.w.ticks += 60 * 60 * TICKS as u32;
        assert!(buyback_quote(g, hero).0 > early);
    }
}
