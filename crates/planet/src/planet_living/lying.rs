use super::session::{Need, Stand};
use jayzee_world::place::{BodyKey, Place, Shape, Shapes};
use jayzee_world::state::LivingWorld;
use jayzee_world::walk::{self, edge};

pub const LYING_MAX_MM: i32 = walk::LYING_REACH_MM;

pub fn known_about(world: &LivingWorld, at: Place) -> Vec<BodyKey> {
    if !world.has_bodies() {
        return Vec::new();
    }
    let reach = i64::from(LYING_MAX_MM);
    let mut views = edge::neighbours(at, LYING_MAX_MM);
    views.push(at);
    world.bodies().filter(|(_, root)| views.iter().any(|view| view.distance2(root) <= reach * reach)).map(|(body, _)| body).collect()
}

pub fn may_walk(world: &LivingWorld, shapes: &dyn Stand, at: Place) -> bool {
    shapes.has(Need::Around(at, walk::RADIUS_MM)) && known_about(world, at).into_iter().all(|body| !world.has_fallen(body) || shapes.has(Need::Body(body)))
}

pub struct Lying<'a> {
    shapes: &'a dyn Stand,
    fallen: Vec<(BodyKey, Place)>,
}

impl<'a> Lying<'a> {
    pub fn over(world: &LivingWorld, shapes: &'a dyn Stand, fire_is_about: bool) -> Lying<'a> {
        let fallen = if fire_is_about { world.bodies().filter(|(body, _)| world.has_fallen(*body)).collect() } else { Vec::new() };
        Lying { shapes, fallen }
    }
}

impl Shapes for Lying<'_> {
    fn shape(&self, body: BodyKey) -> Option<Shape> {
        self.shapes.shape(body)
    }

    fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
        let mut found = self.shapes.near(at, radius_mm);
        found.extend(self.fallen.iter().filter_map(|(body, root)| {
            let within = |long_mm: i32| {
                let reach = i64::from(radius_mm) + i64::from(long_mm);
                root.distance2(&at) <= reach * reach
            };
            (within(LYING_MAX_MM) && self.shapes.length_mm(*body).is_some_and(within)).then_some(*body)
        }));
        found.sort_unstable();
        found.dedup();
        found
    }
}

impl Stand for Lying<'_> {
    fn has(&self, need: Need) -> bool {
        self.shapes.has(need)
    }

    fn allows(&self, place: Place) -> bool {
        self.shapes.allows(place)
    }

    fn length_mm(&self, body: BodyKey) -> Option<i32> {
        self.shapes.length_mm(body)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::planet_living::shapes::tests::one_trunk;
    use jayzee_world::event::{Act, WorldEvent};
    use jayzee_world::place::{Ground, Spot};

    const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };

    struct Flat;

    impl Ground for Flat {
        fn height_mm(&self, _: Place) -> i32 {
            2_000
        }
    }

    pub(in crate::planet_living) fn felled() -> (LivingWorld, crate::planet_living::shapes::PlanetShapes, BodyKey) {
        let (shapes, body) = one_trunk(HERE, 2_000);
        let mut world = LivingWorld::new(5);
        for tick in 0..900u64 {
            let blow = (tick / 8) as i16;
            let point = [((blow * 7) % 5 - 2) * 8, 1_000 + ((blow * 3) % 5 - 2) * 8, -150];
            let act = Act::Strike { body, point, direction: [0, 0, 127], energy: 60 };
            let event = WorldEvent { tick, actor: 1, seq: tick as u32, act };
            let struck = tick % 8 == 0 && !world.has_fallen(body);
            world.step(if struck { std::slice::from_ref(&event) } else { &[] }, &Flat, &shapes);
        }
        assert!(world.has_fallen(body), "the trunk never fell");
        (world, shapes, body)
    }

    fn torches() -> impl Iterator<Item = Spot> {
        (0..24).map(|heading| {
            let turn = f64::from(heading) * std::f64::consts::TAU / 24.0;
            let place = HERE.moved((libm::cos(turn) * 4_800.0) as i32, (libm::sin(turn) * 4_800.0) as i32);
            Spot { place, height_mm: 2_150 }
        })
    }

    fn lit(world: &LivingWorld, shapes: &dyn Shapes) -> usize {
        torches()
            .filter(|at| {
                let mut world = world.clone();
                let act = Act::Ignite { at: *at, radius_mm: 900, power: 255 };
                world.step(&[WorldEvent { tick: world.clock.tick, actor: 1, seq: 9_000, act }], &Flat, shapes);
                world.fires().next().is_some()
            })
            .count()
    }

    #[test]
    fn the_far_end_of_a_felled_trunk_can_be_lit_and_only_where_it_lies() {
        let (world, shapes, body) = felled();
        assert_eq!(lit(&world, &shapes), 0);
        let lying = Lying::over(&world, &shapes, true);
        let count = lit(&world, &lying);
        assert!((1..=6).contains(&count), "{count} of 24 torches lit the trunk");
        assert_eq!(lying.near(HERE.moved(60_000, 0), 1_000), vec![]);
        assert_eq!(lying.near(HERE.moved(4_800, 0), 900), vec![body]);
    }

    struct Unloaded<'a>(&'a dyn Stand);

    impl Shapes for Unloaded<'_> {
        fn shape(&self, body: BodyKey) -> Option<Shape> {
            self.0.shape(body)
        }

        fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
            self.0.near(at, radius_mm)
        }
    }

    impl Stand for Unloaded<'_> {
        fn has(&self, need: Need) -> bool {
            matches!(need, Need::Around(..))
        }

        fn allows(&self, place: Place) -> bool {
            self.0.allows(place)
        }

        fn length_mm(&self, body: BodyKey) -> Option<i32> {
            self.0.length_mm(body)
        }
    }

    #[test]
    fn a_walker_waits_for_the_fallen_trunks_that_may_reach_them_and_for_no_others() {
        let (world, shapes, body) = felled();
        let (beside, beyond) = (HERE.moved(20_000, 0), HERE.moved(31_000, 0));
        assert_eq!((known_about(&world, beside), known_about(&world, beyond)), (vec![body], vec![]));
        assert!(may_walk(&world, &shapes, beside));
        assert!(!may_walk(&world, &Unloaded(&shapes), beside));
        assert!(may_walk(&world, &Unloaded(&shapes), beyond));
        assert!(may_walk(&LivingWorld::new(5), &Unloaded(&shapes), beside));
    }

    #[test]
    fn a_standing_trunk_is_found_only_at_its_foot() {
        let (shapes, _) = one_trunk(HERE, 2_000);
        let lying = Lying::over(&LivingWorld::new(5), &shapes, true);
        assert_eq!(lying.near(HERE.moved(4_800, 0), 900), vec![]);
        assert_eq!(lying.near(HERE.moved(600, 0), 900).len(), 1);
    }
}
