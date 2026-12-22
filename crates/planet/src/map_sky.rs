use crate::planet_water::world_clock::WorldClockNow;
use jayzee_world::clock::{TICKS_PER_SECOND, WorldClock};
use jayzee_world::hash::Fnv;
use jayzee_world::weather::Front;
use std::f64::consts::TAU;

const FAIR: u8 = 0;
const OVERCAST: u8 = 1;
const RAIN: u8 = 2;
const STORM: u8 = 3;
const FOG: u8 = 4;
const SPELL_TICKS: u64 = 180 * TICKS_PER_SECOND as u64;
const SPELLS: [u8; 15] = [FAIR, FAIR, FAIR, FAIR, FAIR, FAIR, OVERCAST, OVERCAST, OVERCAST, OVERCAST, RAIN, RAIN, RAIN, STORM, FOG];
const LIGHT_MIDDLE: f64 = 0.38;
const LIGHT_SWING: f64 = 0.08;
const LIGHT_PERIOD_TICKS: f64 = 2400.0 * TICKS_PER_SECOND as f64;
const JUMP_TICKS: f64 = 160.0;
const LEAD_TICKS: f64 = 32.0;
const FASTEST: f64 = 2.0;

pub fn match_seed(pack: &str, heroes: &[u8]) -> u64 {
    Fnv::default().bytes(pack.as_bytes()).bytes(heroes).0
}

fn spell(seed: u64, index: u64) -> u8 {
    if index == 0 {
        return FAIR;
    }
    let drawn = Fnv::default().u64(seed).u64(index).0;
    SPELLS[((drawn ^ (drawn >> 32)) % SPELLS.len() as u64) as usize]
}

pub fn front(clock: WorldClock) -> Front {
    let index = clock.tick / SPELL_TICKS;
    let kind = spell(clock.seed, index);
    if index == 0 {
        return Front::steady(kind);
    }
    Front::steady(spell(clock.seed, index - 1)).turned(kind, WorldClock { seed: clock.seed, tick: index * SPELL_TICKS })
}

pub fn light_fraction(ticks: f64) -> f64 {
    LIGHT_MIDDLE + LIGHT_SWING * (TAU * (ticks / LIGHT_PERIOD_TICKS).fract()).sin()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShownClock(Option<f64>);

impl ShownClock {
    pub fn follow(&mut self, match_tick: u64, delta_s: f64) -> f64 {
        let target = match_tick as f64;
        let next = match self.0 {
            Some(shown) if (target - shown).abs() <= JUMP_TICKS => {
                let rate = (1.0 + (target - shown) / LEAD_TICKS).clamp(0.0, FASTEST);
                shown + delta_s * f64::from(TICKS_PER_SECOND) * rate
            }
            _ => target,
        };
        self.0 = Some(next);
        next
    }
}

pub fn sky_at(seed: u64, ticks: f64) -> WorldClockNow {
    let whole = ticks.max(0.0).floor();
    let clock = WorldClock { seed, tick: whole as u64 };
    WorldClockNow { clock, fraction: (ticks - whole).clamp(0.0, 1.0), front: front(clock) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_sky::light::evaluate;
    use jayzee_world::weather::EASE_TICKS;

    const FRAME_S: f64 = 1.0 / 60.0;

    #[test]
    fn a_late_joiner_sees_the_weather_of_the_match_from_its_tick_alone() {
        let seed = match_seed("moba", &[3, 9, 1, 0, 0, 7, 7, 2, 5, 4]);
        for tick in (0..SPELL_TICKS * 40).step_by(977) {
            assert_eq!(sky_at(seed, tick as f64 + 0.25), sky_at(seed, tick as f64 + 0.25));
        }
        let kinds: std::collections::BTreeSet<u8> = (0..400).map(|index| spell(seed, index)).collect();
        assert_eq!(kinds, (FAIR..=FOG).collect(), "every kind of weather comes round");
        assert_eq!(spell(seed, 0), FAIR, "a match opens under a fair sky");
    }

    #[test]
    fn two_line_ups_and_two_games_get_their_own_weather() {
        let of = |seed: u64| (0..64).map(|index| spell(seed, index)).collect::<Vec<_>>();
        let one = of(match_seed("moba", &[1, 2, 3]));
        assert_ne!(one, of(match_seed("moba", &[1, 2, 4])));
        assert_ne!(one, of(match_seed("bota", &[1, 2, 3])));
    }

    #[test]
    fn the_weather_never_steps() {
        let seed = match_seed("moba", &[8; 10]);
        let mut before = front(WorldClock { seed, tick: 0 }).climate(WorldClock { seed, tick: 0 }, 0.0);
        let mut most = 0.0f64;
        for tick in 1..SPELL_TICKS * 24 {
            let clock = WorldClock { seed, tick };
            let now = front(clock).climate(clock, 0.0);
            most = most.max((now.cloud - before.cloud).abs()).max((now.haze - before.haze).abs());
            before = now;
        }
        assert!(most > 0.0 && most < 4.0 / EASE_TICKS as f64, "the largest change in one tick is {most}");
    }

    #[test]
    fn the_sun_stays_high_enough_to_read_the_map_and_moves() {
        let elevation = |ticks: f64| evaluate(light_fraction(ticks)).direction.y.asin().to_degrees();
        let seen: Vec<f64> = (0..200).map(|step| elevation(step as f64 / 200.0 * LIGHT_PERIOD_TICKS)).collect();
        let (low, high) = seen.iter().fold((f64::MAX, f64::MIN), |(low, high), at| (low.min(*at), high.max(*at)));
        assert!(low > 20.0 && high < 70.0 && high - low > 20.0, "{low} to {high} degrees");
        assert!((elevation(LIGHT_PERIOD_TICKS * 3.0 + 5.0) - elevation(5.0)).abs() < 1e-6);
    }

    #[test]
    fn the_shown_clock_stays_with_a_steady_match() {
        let mut shown = ShownClock::default();
        let mut last = shown.follow(0, FRAME_S);
        for frame in 1..3600 {
            let tick = (f64::from(frame) * FRAME_S * f64::from(TICKS_PER_SECOND)).floor();
            let next = shown.follow(tick as u64, FRAME_S);
            assert!(next > last && next - last < 0.35, "one frame moved the sky {} ticks", next - last);
            assert!((next - tick).abs() < 2.0, "{next} for tick {tick}");
            last = next;
        }
    }

    #[test]
    fn a_stalled_match_brings_the_sky_to_rest_and_it_never_runs_back() {
        let mut shown = ShownClock::default();
        let mut last = shown.follow(1000, FRAME_S);
        for _ in 0..60 * 60 {
            let next = shown.follow(1000, FRAME_S);
            assert!(next >= last);
            last = next;
        }
        assert!(last < 1000.0 + LEAD_TICKS + 1.0, "the sky ran on to {last}");
        let resumed = shown.follow(1001, FRAME_S);
        assert!(resumed >= last && resumed - last < 0.6);
        assert_eq!(shown.follow(90_000, FRAME_S), 90_000.0, "a page that caught up shows the tick it reached");
    }

    #[test]
    fn a_tick_and_its_fraction_make_the_shown_moment() {
        let now = sky_at(5, 1234.75);
        assert_eq!((now.clock.seed, now.clock.tick), (5, 1234));
        assert!((now.fraction - 0.75).abs() < 1e-9);
    }
}
