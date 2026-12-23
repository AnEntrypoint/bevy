use super::chart::Chart;
use bevy::math::DAffine3;
use bevy::prelude::*;
use jayzee_world::fire::{Emitter, Stance};
use jayzee_world::place::{BodyKey, ChunkKey, Shape, Shapes};
use jayzee_world::state::{Happening, LivingWorld, Part};
use jayzee_world::clock::WorldClock;
use jayzee_world::weather::{EASE_TICKS, Front};

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct Happened {
    pub tick: u64,
    pub happening: Happening,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SandChanged {
    pub chunk: ChunkKey,
    pub has_moved_sand: bool,
}

#[derive(Message, Clone, Debug)]
pub struct BodyChanged {
    pub body: BodyKey,
    pub shape: Shape,
    pub left_handed_body_to_world: DAffine3,
    pub has_broken: bool,
    pub has_burn: bool,
}

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct FrontChanged {
    pub front: Front,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShownTick {
    pub tick: u64,
    pub fraction: f64,
}

const CATCH_UP: f64 = 0.15;
const RATE_MAX: f64 = 4.0;
const JUMP_TICKS: f64 = 160.0;

impl ShownTick {
    pub fn advanced(self, delta_ticks: f64, confirmed: u64) -> ShownTick {
        let shown = self.tick as f64 + self.fraction;
        let newest = confirmed as f64;
        if newest - shown > JUMP_TICKS || shown > newest {
            return ShownTick { tick: confirmed, fraction: 0.0 };
        }
        let rate = (1.0 + (newest - shown - 1.0) * CATCH_UP).clamp(0.5, RATE_MAX);
        let next = (shown + delta_ticks * rate).min(newest);
        ShownTick { tick: next as u64, fraction: next.fract() }
    }
}

pub fn drawn_front(drawn: Option<Front>, confirmed: Front, clock: WorldClock) -> Front {
    let Some(drawn) = drawn.filter(|drawn| drawn.since <= clock.tick) else { return confirmed };
    let settled = |front: Front| front.since + EASE_TICKS <= clock.tick;
    if drawn.to == confirmed.to && settled(drawn) && settled(confirmed) {
        return confirmed;
    }
    drawn.turned(confirmed.to, clock)
}

pub fn has_moved_sand(world: &LivingWorld, chunk: ChunkKey) -> bool {
    world.sand.chunk(chunk).is_some_and(|chunk| chunk.deltas().iter().any(|delta| *delta != 0))
}

pub fn body_changed(world: &LivingWorld, chart: &Chart, shapes: &dyn Shapes, body: BodyKey) -> Option<BodyChanged> {
    let shape = shapes.shape(body)?;
    let left_handed_body_to_world = chart.left_handed_body_to_world(&shape);
    Some(BodyChanged { body, shape, left_handed_body_to_world, has_broken: world.is_broken(body), has_burn: world.is_burnt(body) })
}

pub fn emitters(world: &LivingWorld, shapes: &dyn Shapes, tick: u64, out: &mut Vec<Emitter>) {
    for (body, burn) in world.fires() {
        if let Some(shape) = shapes.shape(body) {
            let broken = world.broken(body);
            burn.emitters_on(&shape, broken.as_deref().map(|broken| Stance { broken, tick }), out);
        }
    }
}

pub fn sorted(parts: Vec<Part>) -> (bool, Vec<ChunkKey>, Vec<BodyKey>) {
    let (mut clock, mut chunks, mut bodies) = (false, Vec::new(), Vec::new());
    for part in parts {
        match part {
            Part::Clock => clock = true,
            Part::Sand(chunk) => chunks.push(chunk),
            Part::Body(body) => bodies.push(body),
        }
    }
    (clock, chunks, bodies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_front_confirmed_late_and_one_that_interrupts_it_turn_the_drawn_weather_without_a_step() {
        let at = |tick: u64| WorldClock { seed: 3, tick };
        for lag in [0, 1, 48, 80] {
            let mut confirmed = Front::default();
            let mut drawn = None;
            let mut last: Option<f64> = None;
            for quarter in 0..4_000u64 {
                let (tick, fraction) = (100 + quarter / 4, (quarter % 4) as f64 / 4.0);
                if quarter % 4 == 0 {
                    for (turn, kind) in [(200, 3), (300, 4), (330, 1)] {
                        if tick == turn + lag {
                            confirmed = confirmed.turned(kind, at(turn));
                        }
                    }
                }
                let front = drawn_front(drawn, confirmed, at(tick));
                let wind = front.climate(at(tick), fraction).wind;
                assert!(last.is_none_or(|last| (wind - last).abs() < 0.012), "{last:?} to {wind} at tick {tick}, {lag} behind");
                (drawn, last) = (Some(front), Some(wind));
            }
            assert_eq!(drawn, Some(confirmed));
        }
    }

    #[test]
    fn a_new_guest_and_a_restarted_room_are_shown_the_confirmed_front_at_once() {
        let clock = WorldClock { seed: 3, tick: 500 };
        let confirmed = Front::steady(1).turned(3, WorldClock { seed: 3, tick: 400 });
        assert_eq!(drawn_front(None, confirmed, clock), confirmed);
        let later = Front::steady(2).turned(4, WorldClock { seed: 3, tick: 900 });
        assert_eq!(drawn_front(Some(later), confirmed, clock), confirmed);
    }

    #[test]
    fn the_shown_tick_moves_evenly_through_ticks_that_arrive_in_bursts() {
        let mut shown = ShownTick::default();
        let mut last = 0.0;
        for frame in 0..3000u64 {
            let confirmed = frame * 16 / 60 / 8 * 8;
            let next = shown.advanced(16.0 / 60.0, confirmed);
            let now = next.tick as f64 + next.fraction;
            assert!(now <= confirmed as f64 && now >= last, "{now} after {last} of {confirmed}");
            assert!(now - last < 1.2, "{}", now - last);
            (shown, last) = (next, now);
        }
        assert!(last > 780.0, "{last}");
    }

    #[test]
    fn a_long_absence_is_skipped_and_a_restart_is_followed_back() {
        let shown = ShownTick { tick: 10, fraction: 0.5 };
        assert_eq!(shown.advanced(0.3, 5000), ShownTick { tick: 5000, fraction: 0.0 });
        assert_eq!(shown.advanced(0.3, 2), ShownTick { tick: 2, fraction: 0.0 });
    }
}
