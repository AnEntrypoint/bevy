use crate::planet_veg::gpu::draw::FrozenAnimation;
use bevy::prelude::*;
use jayzee_world::clock::{TICKS_PER_SECOND, WorldClock};
use jayzee_world::weather::Front;
use jayzee_world::wind;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldClockNow {
    pub clock: WorldClock,
    pub fraction: f64,
    pub front: Front,
}

impl WorldClockNow {
    pub fn seconds(&self) -> f64 {
        wind::seconds(self.clock, self.fraction)
    }

    fn advanced(self, delta_s: f64) -> Self {
        let ticks = self.fraction + delta_s * f64::from(TICKS_PER_SECOND);
        let whole = ticks.floor();
        Self { clock: WorldClock { tick: self.clock.tick + whole as u64, ..self.clock }, fraction: ticks - whole, ..self }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldClockSet;

fn advance_world_clock(time: Res<Time>, frozen: Option<Res<FrozenAnimation>>, mut now: ResMut<WorldClockNow>, mut kept: Local<Option<WorldClockNow>>) {
    if frozen.is_some() {
        now.set_if_neq(WorldClockNow::default());
        *kept = None;
        return;
    }
    let driven = kept.is_some_and(|kept| kept != *now);
    if !driven {
        let next = now.advanced(time.delta_secs_f64());
        now.set_if_neq(next);
    }
    *kept = Some(*now);
}

pub struct WorldClockPlugin;

impl WorldClockPlugin {
    pub fn ensure(app: &mut App) {
        if !app.is_plugin_added::<Self>() {
            app.add_plugins(Self);
        }
    }
}

impl Plugin for WorldClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldClockNow>().add_systems(PreUpdate, advance_world_clock.in_set(WorldClockSet));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>();
        WorldClockPlugin::ensure(&mut app);
        WorldClockPlugin::ensure(&mut app);
        app
    }

    fn frame(app: &mut App, ms: u64) -> WorldClockNow {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        app.update();
        *app.world().resource::<WorldClockNow>()
    }

    #[test]
    fn a_page_nobody_drives_counts_its_own_frames_into_ticks() {
        let mut app = app();
        for _ in 0..10 {
            frame(&mut app, 40);
        }
        let now = *app.world().resource::<WorldClockNow>();
        assert_eq!(now.clock.tick, 6);
        assert!((now.fraction - 0.4).abs() < 1e-9 && (now.seconds() - 0.4).abs() < 1e-9, "{now:?}");
    }

    #[test]
    fn a_driven_clock_is_shown_as_it_was_set_and_runs_on_when_the_driver_stops() {
        let mut app = app();
        frame(&mut app, 16);
        for tick in 9000..9005 {
            let set = WorldClockNow { clock: WorldClock { seed: 7, tick }, fraction: 0.25, front: Front::steady(2) };
            *app.world_mut().resource_mut::<WorldClockNow>() = set;
            assert_eq!(frame(&mut app, 16), set);
        }
        let alone = frame(&mut app, 250);
        assert_eq!((alone.clock.seed, alone.clock.tick, alone.front), (7, 9008, Front::steady(2)));
    }

    #[test]
    fn a_frozen_page_shows_the_first_tick_whoever_drives_it() {
        let mut app = app();
        frame(&mut app, 500);
        app.insert_resource(FrozenAnimation);
        *app.world_mut().resource_mut::<WorldClockNow>() = WorldClockNow { clock: WorldClock { seed: 7, tick: 123 }, fraction: 0.5, front: Front::steady(3) };
        assert_eq!(frame(&mut app, 500), WorldClockNow::default());
    }
}
