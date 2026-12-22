use bevy::prelude::{Resource, Vec2, Vec3};
use jayzee_engine::heightfield::Heightfield;

use super::scene_math::CAMERA_DISTANCE;

const REFINE_STEPS: usize = 24;
const MIN_REACH: f32 = 0.5;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ScenePick {
    pub ground: Option<(f32, f32)>,
    pub unit: Option<u32>,
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SceneCamera {
    pub centre: Vec2,
    pub distance: f32,
}

impl Default for SceneCamera {
    fn default() -> Self {
        SceneCamera { centre: Vec2::ZERO, distance: CAMERA_DISTANCE }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: u32,
    pub centre: Vec3,
    pub radius: f32,
}

pub fn target(id: u32, feet: Vec3, size: f32, height: f32) -> Target {
    let radius = (size.max(height) / 2.0).max(MIN_REACH);
    Target { id, centre: feet + Vec3::Y * (height / 2.0), radius }
}

#[derive(Resource, Clone, Debug)]
pub struct Ground {
    pub field: Heightfield,
    low: f32,
    high: f32,
}

impl Ground {
    pub fn new(field: Heightfield) -> Ground {
        let low = field.corners.iter().copied().fold(f32::INFINITY, f32::min);
        let high = field.corners.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        Ground { field, low, high }
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.field.w as f32, self.field.h as f32)
    }
}

fn span_over_map(ground: &Ground, origin: Vec3, direction: Vec3) -> Option<(f32, f32)> {
    let field = &ground.field;
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    let slabs = [(origin.x, direction.x, 0.0, field.w as f32), (origin.y, direction.y, ground.low - 0.01, ground.high + 0.01), (origin.z, direction.z, 0.0, field.h as f32)];
    for (start, step, from, to) in slabs {
        if step.abs() < 1e-9 {
            if start < from || start > to {
                return None;
            }
            continue;
        }
        let (a, b) = ((from - start) / step, (to - start) / step);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far && far.is_finite()).then_some((near, far))
}

pub fn ray_ground(ground: &Ground, origin: Vec3, direction: Vec3) -> Option<Vec3> {
    let field = &ground.field;
    if field.w == 0 || field.h == 0 {
        return None;
    }
    let (near, far) = span_over_map(ground, origin, direction)?;
    let above = |t: f32| {
        let p = origin + direction * t;
        p.y - field.at(p.x, p.z)
    };
    let across = Vec2::new(direction.x, direction.z).length();
    let steps = (((far - near) * across * 4.0).ceil() as usize).max(1);
    let stride = (far - near) / steps as f32;
    let mut clear = near;
    if above(near) < 0.0 {
        return None;
    }
    for i in 1..=steps {
        let t = near + stride * i as f32;
        if above(t) > 0.0 {
            clear = t;
            continue;
        }
        let (mut high, mut low) = (clear, t);
        for _ in 0..REFINE_STEPS {
            let mid = (high + low) / 2.0;
            if above(mid) > 0.0 { high = mid } else { low = mid }
        }
        let hit = origin + direction * low;
        return Some(Vec3::new(hit.x, field.at(hit.x, hit.z), hit.z));
    }
    None
}

pub fn ray_sphere(origin: Vec3, direction: Vec3, centre: Vec3, radius: f32) -> Option<f32> {
    let to = centre - origin;
    let along = to.dot(direction);
    let miss = to.length_squared() - along * along;
    let reach = radius * radius - miss;
    if reach < 0.0 {
        return None;
    }
    let half = reach.sqrt();
    if along + half < 0.0 {
        return None;
    }
    Some((along - half).max(0.0))
}

pub fn nearest_target(origin: Vec3, direction: Vec3, targets: impl Iterator<Item = Target>) -> Option<u32> {
    let off_axis = |t: &Target| (t.centre - origin).cross(direction).length() / t.radius;
    targets
        .filter(|t| ray_sphere(origin, direction, t.centre, t.radius).is_some())
        .min_by(|a, b| off_axis(a).total_cmp(&off_axis(b)).then(a.id.cmp(&b.id)))
        .map(|t| t.id)
}

pub fn pick(ground: &Ground, origin: Vec3, direction: Vec3, targets: impl Iterator<Item = Target>) -> ScenePick {
    ScenePick { ground: ray_ground(ground, origin, direction).map(|p| (p.x, p.z)), unit: nearest_target(origin, direction, targets) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::scene_math::{camera_eye, CAMERA_DISTANCE};
    use jayzee_engine::adapter::load_native;

    fn moba_ground() -> Ground {
        let world = load_native(include_bytes!("../../testdata/moba/moba.osdt"), include_str!("../../testdata/moba/attr_rules.txt"), 1024).expect("moba loads");
        Ground::new(Heightfield::from_grid(&world.grid))
    }

    #[test]
    fn a_ray_from_the_camera_lands_on_the_ground_it_looks_at() {
        let map = moba_ground();
        let field = &map.field;
        for (x, z) in [(0.25, 0.25), (0.5, 0.5), (0.3, 0.7), (0.8, 0.6)] {
            let (x, z) = (x * field.w as f32, z * field.h as f32);
            let ground = Vec3::new(x, field.at(x, z), z);
            let eye = camera_eye(ground, CAMERA_DISTANCE);
            let direction = (ground - eye).normalize();
            let hit = ray_ground(&map, eye, direction).expect("the ray meets the map");
            assert!((hit.y - field.at(hit.x, hit.z)).abs() < 1e-4);
            assert!(hit.distance(eye) <= ground.distance(eye) + 1e-2, "nothing nearer is passed through: {hit} for {ground}");
            let beside = (hit - eye).cross(direction).length();
            assert!(beside < 1e-2, "the hit lies on the ray: {beside}");
        }
    }

    #[test]
    fn a_ridge_hides_the_ground_behind_it() {
        let mut field = Heightfield { w: 8, h: 8, corners: vec![0.0; 81] };
        for cx in 0..=8 {
            field.corners[4 * 9 + cx] = 3.0;
        }
        let map = Ground::new(field);
        let origin = Vec3::new(4.0, 2.5, 7.5);
        let hit = ray_ground(&map, origin, Vec3::new(0.0, -0.2, -1.0).normalize()).expect("hits the ridge");
        assert!(hit.z > 4.0, "stops at the near face: {hit}");
        assert!(ray_ground(&map, origin, Vec3::Y).is_none(), "the sky has no ground");
        assert!(ray_ground(&map, Vec3::new(40.0, 5.0, 4.0), Vec3::NEG_Y).is_none(), "neither has the void beside the map");
    }

    #[test]
    fn the_unit_nearest_the_cursor_line_is_picked_and_a_miss_picks_none() {
        let origin = Vec3::new(0.0, 10.0, 0.0);
        let units = [target(3, Vec3::new(0.6, 0.0, 0.0), 1.8, 1.8), target(9, Vec3::new(-0.1, 0.0, 0.0), 1.8, 1.8)];
        assert_eq!(nearest_target(origin, Vec3::NEG_Y, units.into_iter()), Some(9));
        assert_eq!(nearest_target(origin, Vec3::Y, units.into_iter()), None, "units behind the eye are not picked");
        assert_eq!(nearest_target(Vec3::new(5.0, 10.0, 0.0), Vec3::NEG_Y, units.into_iter()), None);
        let small = target(4, Vec3::ZERO, 0.1, 0.1);
        assert_eq!(small.radius, MIN_REACH, "a small unit keeps a reach the cursor can hit");
    }
}
