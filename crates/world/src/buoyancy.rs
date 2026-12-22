use crate::flood;
use crate::place::{Ground, Spot};
use crate::sand::OFF_FACE_MM;
use crate::state::LivingWorld;
use crate::{sea, tide};

pub const WATER_KG_M3: f32 = 1000.0;
pub const GRAVITY_M_S2: f32 = 9.81;
const DRAG: f32 = 0.9;
const STIR_PER_S: f32 = 1.4;
const TICK_S: f32 = 1.0 / 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hull {
    pub anchor: Spot,
    pub volume_m3: f32,
    pub mass_kg: f32,
    pub column_m: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Force {
    pub total: [f32; 3],
    pub at: Vec<[f32; 3]>,
    pub wet: f32,
}

struct Water {
    height_m: f32,
    slope: [f32; 2],
    velocity: [f32; 3],
}

fn water(world: &LivingWorld, ground: &dyn Ground, fraction: f64, spot: Spot) -> Option<Water> {
    let floor = ground.height_mm(spot.place);
    if floor != OFF_FACE_MM && floor < tide::level_mm(world.clock) {
        let point = sea::surface(world.clock, fraction, world.front, spot.place);
        return Some(Water {
            height_m: (point.height - f64::from(spot.height_mm) / 1000.0) as f32,
            slope: point.slope.map(|s| s as f32),
            velocity: point.velocity.map(|v| v as f32),
        });
    }
    let level = flood::water_mm(&world.sand, ground, world.clock, spot.place)?;
    Some(Water { height_m: (level - spot.height_mm) as f32 / 1000.0, slope: [0.0; 2], velocity: [0.0; 3] })
}

pub fn lift(points: &[[f32; 3]], velocities: &[[f32; 3]], hull: &Hull, world: &LivingWorld, ground: &dyn Ground, fraction: f64) -> Force {
    let mut force = Force { at: Vec::with_capacity(points.len()), ..Force::default() };
    let count = points.len().max(1) as f32;
    let share = hull.volume_m3 / count;
    let face = share.max(0.0).powf(2.0 / 3.0);
    let stiffest = hull.mass_kg / (count * 2.0 * TICK_S);
    for (k, point) in points.iter().enumerate() {
        let [u, up, v] = point.map(|m| (m * 1000.0).round() as i32);
        let spot = Spot { place: hull.anchor.place.moved(u, v), height_mm: hull.anchor.height_mm + up };
        let mut push = [0.0; 3];
        if let Some(water) = water(world, ground, fraction, spot) {
            let wet = (water.height_m / hull.column_m.max(0.01) + 0.5).clamp(0.0, 1.0);
            if wet > 0.0 {
                let rise = WATER_KG_M3 * GRAVITY_M_S2 * share * wet;
                let own = velocities.get(k).copied().unwrap_or_default();
                let flow = [0, 1, 2].map(|axis| water.velocity[axis] - own[axis]);
                let speed = (flow[0] * flow[0] + flow[1] * flow[1] + flow[2] * flow[2]).sqrt();
                let grip = (WATER_KG_M3 * wet * (STIR_PER_S * share + 0.5 * DRAG * face * speed)).min(stiffest);
                push = [flow[0] * grip - rise * water.slope[0], flow[1] * grip + rise, flow[2] * grip - rise * water.slope[1]];
                force.wet += wet / count;
            }
        }
        for axis in 0..3 {
            force.total[axis] += push[axis];
        }
        force.at.push(push);
    }
    force
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::Place;

    struct Shore;

    impl Ground for Shore {
        fn height_mm(&self, at: Place) -> i32 {
            if at.u < 1000 { -200 } else { 100 }
        }
    }

    struct Deep;

    impl Ground for Deep {
        fn height_mm(&self, _: Place) -> i32 {
            -20_000
        }
    }

    const POOL: Place = Place { face: 0, u: 2500, v: 20_000 };
    const CORNERS: [[f32; 3]; 4] = [[-0.2, 0.0, -0.2], [0.2, 0.0, -0.2], [0.2, 0.0, 0.2], [-0.2, 0.0, 0.2]];

    fn crate_of(density: f32, place: Place, height_mm: i32) -> Hull {
        let volume_m3 = 0.4 * 0.4 * 0.5;
        Hull { anchor: Spot { place, height_mm }, volume_m3, mass_kg: volume_m3 * density, column_m: 0.5 }
    }

    fn pool() -> LivingWorld {
        let mut world = LivingWorld::new(3);
        for _ in 0..3 {
            world.sand.dig(&Shore, Place { u: 1200, ..POOL }, 800, 1300);
            world.sand.dig(&Shore, POOL, 1600, 1300);
        }
        world
    }

    fn float(world: &LivingWorld, ground: &dyn Ground, hull: Hull, ticks: usize, mut seen: impl FnMut(f32)) {
        let (mut height, mut speed) = (hull.anchor.height_mm as f32 / 1000.0, 0.0);
        for _ in 0..ticks * 4 {
            let hull = Hull { anchor: Spot { height_mm: (height * 1000.0).round() as i32, ..hull.anchor }, ..hull };
            let force = lift(&CORNERS, &[[0.0, speed, 0.0]; 4], &hull, world, ground, 0.0);
            speed += (force.total[1] / hull.mass_kg - GRAVITY_M_S2) / 64.0;
            height += speed / 64.0;
            seen(height);
        }
    }

    #[test]
    fn a_floating_box_settles_at_its_draught() {
        let world = pool();
        assert_eq!(flood::water_mm(&world.sand, &Shore, world.clock, POOL), Some(0));
        for density in [300.0, 600.0, 850.0] {
            let mut last = Vec::new();
            float(&world, &Shore, crate_of(density, POOL, 700), 320, |height| last.push(height));
            let draught = 0.25 - last[last.len() - 1];
            assert!((draught - 0.5 * density / 1000.0).abs() < 0.01, "{density} kg/m3 floats {draught} m deep");
            assert!(last[last.len() - 64..].iter().all(|h| (h - last[last.len() - 1]).abs() < 0.01), "still bobbing");
        }
    }

    #[test]
    fn a_heavy_box_sinks_and_a_dry_one_feels_nothing() {
        let world = pool();
        let mut last = 0.0;
        float(&world, &Shore, crate_of(1800.0, POOL, 100), 32, |height| last = height);
        assert!(last < -1.0, "{last}");
        let dry = lift(&CORNERS, &[], &crate_of(500.0, Place { u: 9000, ..POOL }, -300), &world, &Shore, 0.0);
        assert_eq!(dry.total, [0.0; 3]);
        assert_eq!((dry.at.len(), dry.wet), (4, 0.0));
    }

    #[test]
    fn the_lower_side_is_pushed_up_harder() {
        let world = pool();
        let mut tilted = CORNERS;
        for point in &mut tilted {
            point[1] = point[0] * 0.5;
        }
        let force = lift(&tilted, &[], &crate_of(500.0, POOL, 0), &world, &Shore, 0.0);
        assert!(force.at[0][1] > force.at[1][1] * 1.3);
        assert!((force.at[0][1] - force.at[3][1]).abs() < 0.01);
    }

    #[test]
    fn the_sea_carries_a_box_with_its_waves() {
        let world = LivingWorld::new(3);
        let place = Place { face: 0, u: 40_000_000, v: 40_000_000 };
        let surface = sea::height_mm(world.clock, world.front, place) as f32 / 1000.0;
        let mut last = 0.0;
        float(&world, &Deep, crate_of(500.0, place, 0), 200, |height| last = height);
        assert!((last - surface).abs() < 0.1, "{last} against {surface}");
        let hull = crate_of(500.0, place, (surface * 1000.0) as i32);
        let force = lift(&CORNERS, &[[4.0, 0.0, 0.0]; 4], &hull, &world, &Deep, 0.0);
        assert!(force.total[0] < 0.0 && force.wet > 0.2);
    }
}
