use super::game::{Game, TICKS};
use super::spells::by_rank;

const KIND: &str = "night_stalker";
const HUNTER: &str = "night_stalker_hunter_in_the_night";
const DARKNESS: &str = "night_stalker_darkness";
const DARKNESS_TICKS: i64 = 50 * TICKS;
const STAT_ATTACK_SPEED: usize = 12;
const STAT_SPEED_PCT: usize = 19;
const SPEED_PCT: [i64; 4] = [20, 25, 30, 35];
const ATTACK_SPEED_PCT: [i64; 4] = [45, 60, 75, 90];

#[derive(Default)]
pub struct State {
    pub hunters: Vec<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { hunters } = self;
        hunters.retain(|&hunter| hunter != unit);
    }
}

fn find_hunters(g: &Game) -> Vec<usize> {
    let Some(kind) = g.unit_index(KIND).and_then(|k| i32::try_from(k).ok()) else { return Vec::new() };
    (0..g.unit_count()).filter(|&u| g.w.type_of[u] == kind && g.alive(u)).collect()
}

fn set_bonus(g: &mut Game, unit: usize, counter: &str, code: usize, target: i64) {
    let previous = g.counter(unit, counter);
    if target != previous {
        g.add_stat(unit, code, target - previous);
        g.set_counter(unit, counter, target);
    }
}

fn apply_hunter(g: &mut Game, unit: usize) {
    let rank = if g.is_night() { g.rank_of(unit, HUNTER) } else { 0 };
    let (speed, attack_speed) = if rank > 0 { (by_rank(&SPEED_PCT, rank), by_rank(&ATTACK_SPEED_PCT, rank)) } else { (0, 0) };
    set_bonus(g, unit, "hunter_speed_pct", STAT_SPEED_PCT, speed);
    set_bonus(g, unit, "hunter_attack_speed_pct", STAT_ATTACK_SPEED, attack_speed);
}

fn force_night(g: &mut Game) {
    let day = g.rule("day_s") * TICKS;
    let night = g.rule("night_s") * TICKS;
    let phase = g.ticks() % (day + night);
    g.set_clock(true, phase.max(day), day, night);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability == DARKNESS {
        let until = g.ticks() + DARKNESS_TICKS;
        g.set_counter(caster, "darkness_until", until);
    }
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    if now % TICKS == 0 {
        let found = find_hunters(g);
        g.r.m.night_stalker.hunters = found;
    }
    if g.r.m.night_stalker.hunters.is_empty() {
        return;
    }
    let hunters = g.r.m.night_stalker.hunters.clone();
    if hunters.iter().any(|&unit| g.counter(unit, "darkness_until") > now) {
        force_night(g);
    }
    for unit in hunters {
        if g.alive(unit) {
            apply_hunter(g, unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;
    use crate::shell::seam::Engine;

    fn hunter_field() -> (Field, usize) {
        let mut f = Field::of("night_stalker", "axe");
        f.learn(HUNTER, 2);
        while f.w.ticks % TICKS as u32 != 0 {
            f.w.ticks += 1;
        }
        let caster = f.caster;
        (f, caster)
    }

    #[test]
    fn the_hunter_is_faster_only_at_night() {
        let (mut f, hunter) = hunter_field();
        let day = f.game().rule("day_s") * TICKS;
        let night = f.game().rule("night_s") * TICKS;
        let base = f.game().stat_value(hunter, STAT_ATTACK_SPEED);
        f.game().set_clock(false, 0, day, night);
        on_tick(&mut f.game());
        assert_eq!(f.game().stat_value(hunter, STAT_ATTACK_SPEED), base);
        f.game().set_clock(true, day, day, night);
        on_tick(&mut f.game());
        assert_eq!(f.game().stat_value(hunter, STAT_ATTACK_SPEED), base + 60);
        f.game().set_clock(false, 0, day, night);
        on_tick(&mut f.game());
        assert_eq!(f.game().stat_value(hunter, STAT_ATTACK_SPEED), base);
    }

    #[test]
    fn darkness_makes_it_night_by_day_in_a_whole_tick() {
        let (mut f, hunter) = hunter_field();
        let run = |f: &mut Field| {
            for _ in 0..=TICKS {
                Engine::tick(&mut f.w, &[]).expect("tick");
                f.r.on_tick(&mut f.w);
            }
        };
        run(&mut f);
        assert!(!f.game().is_night(), "the match opens by day");
        on_cast(&mut f.game(), hunter, DARKNESS);
        run(&mut f);
        assert!(f.game().is_night());
    }

    #[test]
    fn darkness_holds_the_night_for_fifty_seconds() {
        let (mut f, hunter) = hunter_field();
        let day = f.game().rule("day_s") * TICKS;
        let night = f.game().rule("night_s") * TICKS;
        on_cast(&mut f.game(), hunter, DARKNESS);
        f.game().set_clock(false, 0, day, night);
        on_tick(&mut f.game());
        assert!(f.game().is_night());
        f.w.ticks += DARKNESS_TICKS as u32;
        f.game().set_clock(false, 0, day, night);
        on_tick(&mut f.game());
        assert!(!f.game().is_night(), "the night ends with the darkness");
    }
}
