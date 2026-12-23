use jayzee_engine::replay_commands::Command;

use super::game::{milli, Game};
use super::modes;

const PERIOD_SECONDS: f64 = 600.0;
const MESSAGE_SECONDS: f64 = 10.0;
const PUBLISHED: &str = "super_creeps_spawned";

struct Kind {
    kind: &'static str,
    name: &'static str,
}

struct Lane {
    route: i32,
    path: &'static str,
    spawn_milli: [(i64, i64); 2],
}

const KINDS: [Kind; 3] = [
    Kind { kind: "super_creep_golem", name: "Siege Golem" },
    Kind { kind: "super_creep_fish", name: "Scary Fish" },
    Kind { kind: "super_creep_hydra", name: "Ancient Hydra" },
];

const LANES: [Lane; 3] = [
    Lane { route: 1, path: "west", spawn_milli: [(66_750, 226_500), (202_500, 77_000)] },
    Lane { route: 2, path: "middle", spawn_milli: [(88_750, 246_500), (221_500, 104_750)] },
    Lane { route: 3, path: "east", spawn_milli: [(107_750, 269_000), (261_250, 112_000)] },
];

const SIDES: [(u8, &str); 2] = [(0, "Sentinel"), (1, "Scourge")];

#[derive(Default)]
pub struct State {
    spawned: i64,
    published: Option<i64>,
}

fn spawn_round(g: &mut Game) {
    if !modes::has(g, "sc") {
        return;
    }
    let pick = g.random((KINDS.len() * LANES.len()) as i64) as usize;
    let kind = &KINDS[pick / LANES.len() % KINDS.len()];
    let lane = &LANES[pick % LANES.len()];
    for (owner, side) in SIDES {
        let (x, y) = lane.spawn_milli[usize::from(owner)];
        if let Some(index) = g.unit_index(kind.kind) {
            g.r.queued.push(Command::Spawn { handle: 0, index: index as u32, x: milli(x) as i32, y: milli(y) as i32, owner, route: lane.route });
        }
        g.r.m.super_creeps.spawned += 1;
        g.message(None, &format!("{} has spawned for the {side} and is taking the {} path", kind.name, lane.path), MESSAGE_SECONDS);
    }
}

pub fn on_load(g: &mut Game) {
    g.timer("super_creeps", PERIOD_SECONDS, Some(PERIOD_SECONDS), spawn_round);
}

pub fn on_tick(g: &mut Game) {
    let spawned = g.r.m.super_creeps.spawned;
    if g.r.m.super_creeps.published != Some(spawned) {
        g.r.m.super_creeps.published = Some(spawned);
        g.set_var(PUBLISHED, spawned);
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::replay_commands::Command;

    use super::super::game::Game;
    use super::super::modes;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::{on_tick, spawn_round, PUBLISHED};

    #[test]
    fn a_round_sends_the_same_super_creep_down_the_same_lane_for_both_sides_only_in_its_mode() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        spawn_round(&mut g);
        assert!(g.r.queued.is_empty());
        modes::set_codes(&mut g, &["sc"]).expect("super creeps");
        spawn_round(&mut g);
        let sent: Vec<(u32, u8, i32)> = g
            .r
            .queued
            .iter()
            .filter_map(|c| if let Command::Spawn { index, owner, route, .. } = c { Some((*index, *owner, *route)) } else { None })
            .collect();
        assert_eq!(sent.len(), 2);
        assert_eq!((sent[0].0, sent[0].2), (sent[1].0, sent[1].2));
        assert_eq!((sent[0].1, sent[1].1), (0, 1));
        on_tick(&mut g);
        assert_eq!(g.var(PUBLISHED), Some(2));
    }
}
