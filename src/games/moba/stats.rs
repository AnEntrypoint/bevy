use super::aegis;
use super::bounty;
use super::game::{Death, Game, NEUTRAL, PLAYERS};
use super::waves;

pub const HEADERS: [&str; 7] = ["creeps", "denies", "neutrals", "towers", "streak", "kill gold", "gold lost"];

const LANE_CREEPS: [&str; 9] = [
    "creep", "creep_ranged", "creep_siege", "creep_super", "creep_ranged_super", "creep_siege_super", "creep_mega", "creep_ranged_mega", "creep_siege_mega",
];
const TOWERS: [&str; 4] = ["tower", "tower_t2", "tower_t3", "tower_t4"];

pub(super) fn is_lane_creep(live: bool, kind: &str) -> bool {
    LANE_CREEPS.contains(&waves::ruled_kind(live, kind))
}

fn consumable(item: &str) -> Option<i64> {
    match item {
        "clarity" | "flask" | "ward_sentry" | "ward_observer" => Some(1),
        "dust" => Some(2),
        "tango" => Some(4),
        _ => None,
    }
}

pub fn is_tower(kind: &str) -> bool {
    TOWERS.contains(&kind)
}

pub fn add(g: &mut Game, unit: usize, key: &str, n: i64) {
    let held = g.counter(unit, key);
    g.set_counter(unit, key, held + n);
}

pub fn purchased(g: &mut Game, unit: usize, item: &str) {
    if let Some(n) = consumable(item) {
        add(g, unit, "st_consumable", n);
    }
}

pub fn multi(g: &mut Game, unit: usize, n: i64) {
    match n {
        2 => add(g, unit, "st_multi2", 1),
        3 => {
            add(g, unit, "st_multi2", -1);
            add(g, unit, "st_multi3", 1);
        }
        4 => {
            add(g, unit, "st_multi3", -1);
            add(g, unit, "st_multi4", 1);
        }
        n if n > 4 => {
            add(g, unit, "st_multi4", -1);
            add(g, unit, "st_multi5", 1);
        }
        _ => {}
    }
}

pub fn duel(g: &mut Game, killer_player: Option<u8>, victim_player: u8, victim: usize) {
    let Some(by) = killer_player.filter(|&p| p < PLAYERS) else { return };
    if let Some(killer) = bounty::hero_of(g, by) {
        add(g, killer, &format!("st_pk{victim_player}"), 1);
    }
    add(g, victim, &format!("st_pd{by}"), 1);
}

pub fn hero_kills(g: &Game, hero: usize) -> i64 {
    let own = g.owner(hero);
    (0..PLAYERS).filter(|&victim| g.hostile(own, victim)).map(|victim| g.counter(hero, &format!("st_pk{victim}")).max(0)).sum()
}

pub fn peak(g: &mut Game, unit: usize, key: &str, n: i64) {
    if n > g.counter(unit, key) {
        g.set_counter(unit, key, n);
    }
}

pub fn cells(g: &Game, hero: Option<usize>) -> Vec<String> {
    let Some(hero) = hero else { return vec!["-".to_owned(); HEADERS.len()] };
    let held = |key: &str| g.counter(hero, key).to_string();
    vec![
        held("st_creep"),
        held("st_deny"),
        held("st_neutral"),
        format!("{}/{}", held("st_tower"), held("st_tower_deny")),
        held("st_streak"),
        held("st_kill_gold"),
        held("st_gold_lost"),
    ]
}

fn credited_hero(g: &mut Game, killer: Option<usize>, killer_player: Option<u8>) -> Option<usize> {
    let killer = killer?;
    if g.is_hero(killer) {
        return Some(killer);
    }
    let by = killer_player.filter(|&p| p < PLAYERS)?;
    if g.is_summoned(killer) {
        return bounty::hero_of(g, by);
    }
    None
}

pub fn on_died(g: &mut Game, d: &Death) {
    if g.is_hero(d.victim) {
        if !aegis::reincarnating(g, d.victim) {
            duel(g, d.killer_player, d.victim_player, d.victim);
        }
        return;
    }
    let Some(hero) = credited_hero(g, d.killer, d.killer_player) else { return };
    let against = d.killer_player.is_some_and(|p| g.hostile(p, d.victim_player));
    let kind = g.unit_kind(d.victim);
    if is_tower(&kind) {
        add(g, hero, if against { "st_tower" } else { "st_tower_deny" }, 1);
    } else if d.victim_player == NEUTRAL {
        if g.is_spawn_group_unit(d.victim) {
            add(g, hero, "st_neutral", 1);
            add(g, hero, "st_creep", 1);
        }
    } else if is_lane_creep(g.r.live, &kind) {
        add(g, hero, if against { "st_creep" } else { "st_deny" }, 1);
    }
}

#[cfg(test)]
pub(super) mod fixture {
    use crate::games::moba::game::{Death, Game};
    use crate::games::moba::rules::MobaRules;
    use crate::games::moba::witness::MOBA;
    use crate::shell::seam::Engine;
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::world::EngineWorld;

    pub fn world(seats: &[u8]) -> (EngineWorld, MobaRules) {
        let mut w = load_native(MOBA.image, MOBA.rules, 1024).expect("moba loads");
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, seats);
        (w, MobaRules::default())
    }

    pub fn hero(g: &mut Game, player: u8) -> usize {
        super::bounty::hero_of(g, player).expect("a drafted hero")
    }

    pub fn unit(g: &Game, kind: &str, player: u8) -> usize {
        (0..g.unit_count()).find(|&u| g.alive(u) && g.owner(u) == player && g.unit_kind(u) == kind).expect("a unit of the kind")
    }

    pub fn death(g: &Game, victim: usize, killer: Option<usize>) -> Death {
        Death {
            victim,
            victim_player: g.owner(victim),
            killer,
            killer_player: killer.map(|k| g.owner(k)),
            bounty: 0,
            killer_attributed: killer.is_some_and(|k| g.is_hero(k)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hero_kill_counts_a_duel_on_both_heroes() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (killer, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        let d = fixture::death(g, victim, Some(killer));
        on_died(g, &d);
        assert_eq!((g.counter(killer, "st_pk1"), g.counter(victim, "st_pd0")), (1, 1));
        assert_eq!(g.counter(killer, "st_creep"), 0);
        g.w.add_kill(killer, 40);
        assert_eq!((hero_kills(g, killer), hero_kills(g, victim)), (1, 0), "creeps are not in the kill score");
    }

    #[test]
    fn a_lane_creep_is_a_last_hit_for_the_enemy_and_a_deny_for_its_own_side() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        r.live = true;
        let g = &mut Game { w: &mut w, r: &mut r };
        let heroes = [fixture::hero(g, 0), fixture::hero(g, 1)];
        for (side, kinds) in [(0u8, ["sentinel_creep", "sentinel_creep_ranged", "sentinel_creep_siege"]), (1, ["creep", "creep_ranged", "creep_siege"])] {
            let (own, enemy) = (heroes[usize::from(side)], heroes[usize::from(1 - side)]);
            let counted = |g: &Game, hero: usize| (g.counter(hero, "st_creep"), g.counter(hero, "st_deny"));
            for kind in kinds {
                let (enemy_had, own_had) = (counted(g, enemy), counted(g, own));
                let (x, y) = g.position(own);
                let creep = g.spawn(side, kind, x, y).expect("a creep");
                let d = fixture::death(g, creep, Some(enemy));
                on_died(g, &d);
                let d = fixture::death(g, creep, Some(own));
                on_died(g, &d);
                assert_eq!(counted(g, enemy), (enemy_had.0 + 1, enemy_had.1), "{kind}");
                assert_eq!(counted(g, own), (own_had.0, own_had.1 + 1), "{kind}");
            }
        }
    }

    #[test]
    fn a_longer_kill_chain_replaces_the_shorter_one() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        for n in 1..=6 {
            multi(g, hero, n);
        }
        let held = ["st_multi2", "st_multi3", "st_multi4", "st_multi5"].map(|k| g.counter(hero, k));
        assert_eq!(held, [0, 0, -1, 2]);
        assert_eq!(cells(g, None).len(), HEADERS.len());
    }
}
