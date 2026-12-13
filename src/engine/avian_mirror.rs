use std::time::Duration;

use avian3d::prelude::*;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::fixed;
use super::movement_avian::{ground_point, metres, neighbours};
use super::world::EngineWorld;

const TICK_HZ: f64 = 64.0;
const MIN_RADIUS: i32 = 655;
const QUERY_CELLS: i32 = 2;
const EDGE_BAND: i64 = 131;
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Component)]
struct Slot(usize);

pub struct AvianMirror {
    app: App,
    entities: Vec<Option<Entity>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Agreement {
    pub queries: u32,
    pub disagreements: u32,
    pub missing: u32,
    pub extra: u32,
    pub hash: u64,
}

fn effective_radius(world: &EngineWorld, unit: usize) -> i32 {
    world.radius[unit].max(MIN_RADIUS)
}

impl AvianMirror {
    pub fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()));
        app.insert_resource(Time::<Fixed>::from_hz(TICK_HZ));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ)));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.finish();
        app.cleanup();
        Self { app, entities: Vec::new() }
    }

    pub fn sync(&mut self, world: &EngineWorld) {
        if self.entities.len() < world.n {
            self.entities.resize(world.n, None);
        }
        for unit in 0..world.n {
            let alive = world.alive[unit] != 0;
            match (self.entities[unit], alive) {
                (Some(entity), true) => {
                    let point = ground_point(world.pos_x[unit], world.pos_y[unit]);
                    let mut body = self.app.world_mut().entity_mut(entity);
                    if let Some(mut position) = body.get_mut::<Position>() {
                        position.0 = point;
                    }
                    if let Some(mut transform) = body.get_mut::<Transform>() {
                        transform.translation = point;
                    }
                }
                (Some(entity), false) => {
                    self.app.world_mut().despawn(entity);
                    self.entities[unit] = None;
                }
                (None, true) => {
                    let point = ground_point(world.pos_x[unit], world.pos_y[unit]);
                    let entity = self
                        .app
                        .world_mut()
                        .spawn((
                            RigidBody::Kinematic,
                            Collider::sphere(metres(effective_radius(world, unit))),
                            Position::new(point),
                            Transform::from_translation(point),
                            Slot(unit),
                        ))
                        .id();
                    self.entities[unit] = Some(entity);
                }
                (None, false) => {}
            }
        }
        self.app.update();
    }

    pub fn neighbours_at(&mut self, x: i32, y: i32, radius: i32) -> Vec<usize> {
        let mut found = self
            .app
            .world_mut()
            .run_system_once(move |query: SpatialQuery, slots: Query<&Slot>| -> Vec<usize> {
                neighbours(&query, &SpatialQueryFilter::default(), x, y, radius)
                    .into_iter()
                    .filter_map(|entity| slots.get(entity).ok().map(|slot| slot.0))
                    .collect()
            })
            .expect("the neighbour query ran");
        found.sort_unstable();
        found
    }

    pub fn check(&mut self, world: &EngineWorld) -> Agreement {
        let mut agreement = Agreement { hash: FNV_OFFSET, ..Agreement::default() };
        let radius = QUERY_CELLS * fixed::ONE;
        for unit in 0..world.n {
            if world.alive[unit] == 0 {
                continue;
            }
            let (x, y) = (world.pos_x[unit], world.pos_y[unit]);
            let found = self.neighbours_at(x, y, radius);
            let mut certain = Vec::new();
            let mut possible = Vec::new();
            for other in 0..world.n {
                if world.alive[other] == 0 {
                    continue;
                }
                let reach = i64::from(radius) + i64::from(effective_radius(world, other));
                let (dx, dy) = (i64::from(world.pos_x[other] - x), i64::from(world.pos_y[other] - y));
                let squared = dx * dx + dy * dy;
                if squared < (reach - EDGE_BAND).max(0).pow(2) {
                    certain.push(other);
                }
                if squared <= (reach + EDGE_BAND).pow(2) {
                    possible.push(other);
                }
            }
            let missing = certain.iter().filter(|slot| !found.contains(slot)).count() as u32;
            let extra = found.iter().filter(|slot| !possible.contains(slot)).count() as u32;
            agreement.queries += 1;
            agreement.missing += missing;
            agreement.extra += extra;
            if missing + extra > 0 {
                agreement.disagreements += 1;
            }
            for slot in &found {
                agreement.hash = (agreement.hash ^ *slot as u64).wrapping_mul(FNV_PRIME);
            }
            agreement.hash = (agreement.hash ^ u64::MAX).wrapping_mul(FNV_PRIME);
        }
        agreement
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::engine::adapter::{apply_replay_command, load_native};
    use crate::engine::replay::Recording;
    use crate::games::moba::rules::MobaRules;
    use crate::games::moba::witness::MOBA;
    use crate::shell::seam::Engine;

    const INPUT_CODES: [&str; 6] = ["ui", "ta", "tg", "tm", "sg", "sw"];

    fn replay_samples(until: u32, every: u32) -> Vec<(u32, Agreement)> {
        let recording = Recording::parse(MOBA.replay).expect("moba replay parses");
        let mut world = load_native(MOBA.image, MOBA.rules, recording.header.max_units).expect("moba image loads");
        let mut inputs: BTreeMap<u32, Vec<Vec<String>>> = BTreeMap::new();
        for command in &recording.commands {
            if INPUT_CODES.contains(&command.tokens.first().map(String::as_str).unwrap_or("")) {
                inputs.entry(command.tick).or_default().push(command.tokens.clone());
            }
        }
        let mut rules = MobaRules::default();
        let mut mirror = AvianMirror::new();
        let mut samples = Vec::new();
        while world.tick_number() < until {
            let now = world.tick_number();
            for tokens in inputs.get(&now).into_iter().flatten() {
                apply_replay_command(&mut world, tokens).expect("command applies");
            }
            Engine::tick(&mut world, &[]).expect("tick");
            rules.on_tick(&mut world);
            if world.tick_number() % every == 0 {
                mirror.sync(&world);
                samples.push((world.tick_number(), mirror.check(&world)));
            }
        }
        samples
    }

    #[test]
    fn avian_neighbour_queries_agree_with_the_engine_on_the_moba_replay() {
        let samples = replay_samples(192, 32);
        assert!(!samples.is_empty());
        for (tick, agreement) in &samples {
            assert!(agreement.queries > 50, "tick {tick}: only {} queries", agreement.queries);
            assert_eq!(agreement.disagreements, 0, "tick {tick}: {agreement:?}");
        }
    }

    #[test]
    fn two_mirrors_of_the_same_replay_give_identical_query_hashes() {
        assert_eq!(replay_samples(96, 32), replay_samples(96, 32));
    }
}
