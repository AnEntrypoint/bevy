use std::collections::BTreeMap;

use jayzee_engine::replay_commands::Command;

use super::game::{milli, Game, PLAYERS};

pub struct RadiusSpec {
    pub radius_milli: i64,
    pub quiet: i64,
    pub pct: i64,
    pub heal: i64,
}

#[derive(Default)]
pub struct Radius {
    last: BTreeMap<usize, i64>,
    covered: BTreeMap<usize, bool>,
    healed: BTreeMap<usize, i64>,
}

fn threatened(g: &Game, structure: usize, radius: i64) -> bool {
    let owner = g.owner(structure);
    let (x, y) = g.position(structure);
    g.units_near(x, y, radius).into_iter().any(|k| {
        k != structure && !g.is_structure(k) && !g.is_hero(k) && g.owner(k) < PLAYERS && g.hostile(owner, g.owner(k))
    })
}

impl Radius {
    pub fn update(&mut self, g: &mut Game, spec: &RadiusSpec, unit: usize, ticks: i64, scan: bool) {
        if !scan || !g.is_structure(unit) {
            return;
        }
        if threatened(g, unit, milli(spec.radius_milli)) {
            self.last.insert(unit, ticks);
        }
        let covered = ticks - self.last.get(&unit).copied().unwrap_or(0) >= spec.quiet;
        self.covered.insert(unit, covered);
        let heal = if covered { spec.heal } else { 0 };
        if self.healed.insert(unit, heal) != Some(heal) {
            g.r.queued.push(Command::Healing { unit: unit as u32, hp_per_s: heal as i32 });
        }
    }

    pub fn pct(&self, spec: &RadiusSpec, unit: usize) -> i64 {
        if self.covered.get(&unit).copied().unwrap_or(false) { spec.pct } else { 0 }
    }
}

pub struct WindowSpec {
    pub span: i64,
    pub cooldown: i64,
    pub need: i64,
    pub skip: i64,
    pub pct: i64,
}

#[derive(Default)]
pub struct Window {
    live: BTreeMap<i64, i64>,
    ready: BTreeMap<i64, i64>,
}

impl Window {
    pub fn cast(&mut self, spec: &WindowSpec, team: i64, ticks: i64) {
        if self.ready.get(&team).copied().unwrap_or(0) > ticks {
            return;
        }
        self.live.insert(team, ticks + spec.span);
        self.ready.insert(team, ticks + spec.cooldown);
    }

    pub fn reset(&mut self, team: i64) {
        self.ready.insert(team, 0);
    }

    pub fn open(&self, ticks: i64) -> bool {
        self.live.values().any(|&until| until > ticks)
    }

    pub fn pct(&self, g: &Game, spec: &WindowSpec, unit: usize, ticks: i64) -> i64 {
        let player = g.owner(unit);
        if player >= PLAYERS || self.live.get(&g.team(player)).copied().unwrap_or(0) <= ticks {
            return 0;
        }
        let bits = i64::from(g.w.filter_bits(unit));
        if bits & spec.need == spec.need && bits & spec.skip == 0 { spec.pct } else { 0 }
    }
}

pub fn apply(g: &mut Game, sent: &mut Vec<Option<u8>>, pct: impl Fn(&Game, usize) -> i64) {
    let count = g.unit_count();
    if sent.len() < count {
        sent.resize(count, None);
    }
    for unit in 0..count {
        if !g.alive(unit) {
            continue;
        }
        let now = pct(g, unit).clamp(0, 100) as u8;
        if sent[unit] != Some(now) {
            sent[unit] = Some(now);
            g.r.queued.push(Command::Reduction { unit: unit as u32, pct: now });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::*;

    const GLYPH: WindowSpec = WindowSpec { span: 80, cooldown: 4800, need: 64, skip: 0, pct: 100 };
    const BACKDOOR: RadiusSpec = RadiusSpec { radius_milli: 14_000, quiet: 240, pct: 25, heal: 90 };

    #[test]
    fn a_window_covers_only_its_own_team_and_opens_again_after_its_cooldown_or_a_reset() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let (own, other) = (fixture::of_kind(&w, "tower", 0)[0], fixture::of_kind(&w, "tower", 1)[0]);
        let g = Game { w: &mut w, r: &mut r };
        let team = g.team(0);
        let mut window = Window::default();
        window.cast(&GLYPH, team, 10);
        assert_eq!(window.pct(&g, &GLYPH, own, 89), 100);
        assert_eq!(window.pct(&g, &GLYPH, own, 90), 0);
        assert_eq!(window.pct(&g, &GLYPH, other, 50), 0);
        window.cast(&GLYPH, team, 200);
        assert!(!window.open(200), "a cast inside the cooldown opens nothing");
        window.reset(team);
        window.cast(&GLYPH, team, 200);
        assert!(window.open(200));
    }

    #[test]
    fn a_structure_is_covered_and_heals_once_no_enemy_creep_has_been_near_for_the_quiet_time() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let tower = fixture::of_kind(&w, "tower", 0)[0];
        let creep = fixture::spawn_at_hero(&mut w, 1, "creep");
        fixture::stand_beside(&mut w, creep, tower);
        let mut g = Game { w: &mut w, r: &mut r };
        let mut rule = Radius::default();
        rule.update(&mut g, &BACKDOOR, tower, 1000, true);
        assert_eq!(rule.pct(&BACKDOOR, tower), 0);
        g.w.pos_x[creep] = 65_536;
        g.w.pos_y[creep] = 65_536;
        rule.update(&mut g, &BACKDOOR, tower, 1239, true);
        assert_eq!(rule.pct(&BACKDOOR, tower), 0);
        rule.update(&mut g, &BACKDOOR, tower, 1240, true);
        assert_eq!(rule.pct(&BACKDOOR, tower), 25);
        let heals: Vec<i32> = g.r.queued.iter().filter_map(|c| if let Command::Healing { hp_per_s, .. } = c { Some(*hp_per_s) } else { None }).collect();
        assert_eq!(heals, [0, 90]);
    }
}
