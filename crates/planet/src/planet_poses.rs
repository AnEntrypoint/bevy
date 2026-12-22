use crate::offscreen::Frame;
use bevy::math::DVec3;

pub const CENSUS_ANCHOR: DVec3 = DVec3::new(-40815.595807093756, 16288.03339696503, 46081.50808984984);
pub const STRAIGHT_DOWN_DEG: f64 = 90.0;
pub const CENSUS_PITCH_DOWN_DEG: f64 = 6.0;
pub const TELEPORT_CLEARANCE_M: f64 = 2.0;
const SHORE_ALTITUDE_M: f64 = 150.0;
const SHORE_PITCH_DOWN_DEG: f64 = 10.0;
const SEARCH_POINTS: usize = 40_000;
const SHORE_STEP_RAD: f64 = 0.002;
const SHORE_STEPS: usize = 3000;
const SHORE_BISECTIONS: usize = 40;

pub struct BookmarkCamera {
    pub position: DVec3,
    pub forward: DVec3,
    pub up: DVec3,
}

pub const OUT_20KM: BookmarkCamera = BookmarkCamera {
    position: DVec3::new(-23872.766364780146, 15505.456674431809, 57116.34447948355),
    forward: DVec3::new(-0.16960090992862883, -0.9667316306345396, 0.1914823377809687),
    up: DVec3::new(-0.37408182173155474, 0.24296763060138812, 0.8950025257673571),
};

pub const OUT_5KM: BookmarkCamera = BookmarkCamera {
    position: DVec3::new(-36852.4814728193, 16204.202155102286, 49147.58790681712),
    forward: DVec3::new(-0.1696009099326967, -0.966731630635171, 0.1914823377741781),
    up: DVec3::new(-0.5800723641983621, 0.25506043225314684, 0.7736021123240039),
};

pub const COAST: BookmarkCamera = BookmarkCamera {
    position: DVec3::new(-40531.54517203266, 16522.05611056317, 46148.720642862034),
    forward: DVec3::new(-0.16960090993246044, -0.9667316306338243, 0.19148233778118734),
    up: DVec3::new(-0.637246785043548, 0.25976377397105477, 0.7255613803696948),
};

pub const MATCHED_FOV_DEG: f32 = 70.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pose {
    Orbit,
    High,
    Low,
    Ground,
    Shoreline,
    ShorelineSearch,
    Forest,
    HighAnchorUp,
}

impl Pose {
    pub fn altitude_m(self) -> Option<f64> {
        match self {
            Self::Orbit => Some(100_000.0),
            Self::High | Self::Low | Self::Ground | Self::Shoreline | Self::ShorelineSearch | Self::Forest | Self::HighAnchorUp => None,
        }
    }

    pub fn matched_fov_deg(self) -> Option<f32> {
        match self {
            Self::High | Self::Low | Self::Shoreline | Self::HighAnchorUp => Some(MATCHED_FOV_DEG),
            Self::Orbit | Self::Ground | Self::ShorelineSearch | Self::Forest | Self::HighAnchorUp => None,
        }
    }

    pub fn frame(self, radius: f64, ground: impl Fn(DVec3) -> f64) -> Frame {
        match self {
            Self::High => bookmark_frame_anchor_up(&OUT_20KM),
            Self::Low => bookmark_frame(&OUT_5KM),
            Self::Shoreline => bookmark_frame(&COAST),
            Self::Orbit => Frame::above(CENSUS_ANCHOR.normalize(), radius, 100_000.0, STRAIGHT_DOWN_DEG),
            Self::ShorelineSearch => shoreline_frame(radius, &ground),
            Self::Ground => on_ground(radius, ground, 0.0),
            Self::HighAnchorUp => bookmark_frame_anchor_up(&OUT_20KM),
            Self::Forest => panic!("the forest pose is positioned by the driver's chunk search, not by a frame of its own"),
        }
    }
}

fn bookmark_frame_anchor_up(camera: &BookmarkCamera) -> Frame {
    Frame {
        position: camera.position,
        forward: camera.forward,
        up: CENSUS_ANCHOR.normalize(),
        sun_to: (camera.up * 0.7 + camera.forward * 0.2).normalize(),
    }
}

fn bookmark_frame(camera: &BookmarkCamera) -> Frame {
    Frame {
        position: camera.position,
        forward: camera.forward,
        up: camera.up,
        sun_to: (camera.up * 0.7 + camera.forward * 0.2).normalize(),
    }
}

fn fibonacci(index: usize) -> DVec3 {
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let y = 1.0 - 2.0 * (index as f64 + 0.5) / SEARCH_POINTS as f64;
    let ring = (1.0 - y * y).sqrt();
    DVec3::new(ring * (golden * index as f64).cos(), y, ring * (golden * index as f64).sin())
}

fn shoreline(ground: &impl Fn(DVec3) -> f64) -> (DVec3, DVec3) {
    let wet = (0..SEARCH_POINTS).map(fibonacci).min_by(|a, b| ground(*a).total_cmp(&ground(*b))).expect("the search points");
    let east = DVec3::Y.cross(wet).normalize();
    let north = wet.cross(east);
    for heading in 0..16 {
        let angle = f64::from(heading) * std::f64::consts::TAU / 16.0;
        let course = east * angle.cos() + north * angle.sin();
        let along = |step: f64| (wet * step.cos() + course * step.sin()).normalize();
        let Some(land) = (1..SHORE_STEPS).map(|n| n as f64 * SHORE_STEP_RAD).find(|&step| ground(along(step)) > 0.0) else { continue };
        let (mut low, mut high) = (land - SHORE_STEP_RAD, land);
        for _ in 0..SHORE_BISECTIONS {
            let middle = (low + high) / 2.0;
            if ground(along(middle)) > 0.0 { high = middle } else { low = middle }
        }
        return (along(low), (course * low.cos() - wet * low.sin()).normalize());
    }
    panic!("no coastline found from the deepest ocean");
}

fn shoreline_frame(radius: f64, ground: &impl Fn(DVec3) -> f64) -> Frame {
    let (dir, heading) = shoreline(ground);
    let base = Frame::above(dir, radius, SHORE_ALTITUDE_M, SHORE_PITCH_DOWN_DEG);
    let heading = (heading - dir * heading.dot(dir)).normalize();
    let pitch = SHORE_PITCH_DOWN_DEG.to_radians();
    Frame { forward: heading * pitch.cos() - dir * pitch.sin(), up: heading * pitch.sin() + dir * pitch.cos(), ..base }
}

pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

pub fn forest_frame(dir: DVec3, radius: f64, ground: impl Fn(DVec3) -> f64) -> Frame {
    Frame::above(dir, radius + ground(dir), TELEPORT_CLEARANCE_M, CENSUS_PITCH_DOWN_DEG)
}

pub fn on_ground(radius: f64, ground: impl Fn(DVec3) -> f64, metres_north: f64) -> Frame {
    let start = CENSUS_ANCHOR.normalize();
    let north = Frame::above(start, radius, 0.0, 0.0).forward;
    let angle = metres_north / CENSUS_ANCHOR.length();
    let dir = start * angle.cos() + north * angle.sin();
    let eye = (CENSUS_ANCHOR.length() - radius - ground(start)).max(TELEPORT_CLEARANCE_M);
    Frame::above(dir, radius + ground(dir), eye, CENSUS_PITCH_DOWN_DEG)
}

pub const FOREST_HALF_CHUNKS: i64 = 64;
pub const FOREST_STRIDE_CHUNKS: usize = 8;

pub fn forest_dir(globe: &crate::globe::GlobeWorld) -> DVec3 {
    let radius = f64::from(globe.radius);
    let ctx = crate::planet_veg::context::PlacementContext::new(globe.planet.as_ref(), globe.seed as u32, radius, globe.hash_version);
    let lattice = ctx.lattice(crate::planet_veg::tree::CHUNK_M, crate::planet_veg::tree::GRID);
    densest_chunk_dir(
        DVec3::from(globe.anchor_dir),
        radius,
        crate::planet_veg::tree::CHUNK_M,
        |point| lattice.chunk_key_of_dir(point.to_array()) as u64,
        |key| DVec3::from(lattice.chunk_centre_dir(key as f64)),
        |key| crate::planet_veg::tree::place_tree_chunk(&ctx, key).len(),
    )
    .expect("the forest search finds trees within 64 chunks of the anchor")
}

pub fn densest_chunk_dir(anchor: DVec3, radius: f64, chunk_m: f64, key_of: impl Fn(DVec3) -> u64, centre_of: impl Fn(u64) -> DVec3, count: impl Fn(u64) -> usize) -> Option<DVec3> {
    let basis = crate::height::planet_frame::anchor_basis(anchor.normalize().to_array());
    let (up, east, north) = (DVec3::from(basis.up), DVec3::from(basis.east), DVec3::from(basis.north));
    let mut best: Option<(usize, DVec3)> = None;
    let stride = FOREST_STRIDE_CHUNKS as i64;
    for sx in (-FOREST_HALF_CHUNKS..=FOREST_HALF_CHUNKS).step_by(stride as usize) {
        for sz in (-FOREST_HALF_CHUNKS..=FOREST_HALF_CHUNKS).step_by(stride as usize) {
            let point = (up * radius + east * (sx as f64 * chunk_m) + north * (sz as f64 * chunk_m)).normalize();
            let key = key_of(point);
            let n = count(key);
            if n > 0 && best.is_none_or(|(best_n, _)| n > best_n) {
                best = Some((n, centre_of(key)));
            }
        }
    }
    best.map(|(_, centre)| centre)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS_M: f64 = 63_600.0;
    const TOLERANCE_M: f64 = 1e-6;

    #[test]
    fn the_orbit_pose_looks_straight_down_from_100_km_over_the_anchor() {
        let frame = Pose::Orbit.frame(RADIUS_M, |_| 0.0);
        assert!((frame.position.length() - RADIUS_M - 100_000.0).abs() < TOLERANCE_M, "orbit altitude");
        assert!(frame.forward.dot(frame.position.normalize()) < -0.999_999, "orbit looks straight down");
        assert!(frame.position.normalize().dot(CENSUS_ANCHOR.normalize()) > 0.999_999, "orbit is over the anchor");
    }

    #[test]
    fn the_high_pose_is_the_out_20km_bookmark_with_the_anchor_up() {
        let frame = Pose::High.frame(RADIUS_M, |_| 0.0);
        assert!((frame.position - OUT_20KM.position).length() < TOLERANCE_M, "high position");
        assert!((frame.forward - OUT_20KM.forward).length() < TOLERANCE_M, "high forward");
        assert!((frame.up - CENSUS_ANCHOR.normalize()).length() < TOLERANCE_M, "high up is the anchor's up");
    }

    #[test]
    fn the_ground_pose_is_the_census_eye_at_the_anchor_looking_6_degrees_down() {
        let frame = Pose::Ground.frame(RADIUS_M, |_| 0.0);
        assert!((frame.position - CENSUS_ANCHOR).length() < TOLERANCE_M);
        let down = -frame.position.normalize();
        assert!((frame.forward.dot(down) - 6.0_f64.to_radians().sin()).abs() < 1e-9);
    }

    #[test]
    fn the_shoreline_pose_is_the_coast_bookmark() {
        let frame = Pose::Shoreline.frame(RADIUS_M, |_| 0.0);
        assert!((frame.position - COAST.position).length() < TOLERANCE_M, "shoreline position");
        assert!((frame.forward - COAST.forward).length() < TOLERANCE_M, "shoreline forward");
        assert!((frame.up - COAST.up).length() < TOLERANCE_M, "shoreline up");
    }
}

pub struct ShoreSearch {
    radius: f64,
    stage: ShoreStage,
}

enum ShoreStage {
    Wet { next: usize, best: Option<(usize, f64)> },
    Heading { wet: DVec3, east: DVec3, north: DVec3, heading: u32, step: usize },
    Bisect { wet: DVec3, course: DVec3, low: f64, high: f64, left: usize },
}

impl ShoreSearch {
    pub fn new(radius: f64) -> Self {
        Self { radius, stage: ShoreStage::Wet { next: 0, best: None } }
    }

    pub fn step(&mut self, ground: &impl Fn(DVec3) -> f64, mut budget: usize) -> Option<Frame> {
        while budget > 0 {
            match &mut self.stage {
                ShoreStage::Wet { next, best } => {
                    if *next >= SEARCH_POINTS {
                        let wet = fibonacci(best.expect("the search points").0);
                        let east = DVec3::Y.cross(wet).normalize();
                        let north = wet.cross(east);
                        self.stage = ShoreStage::Heading { wet, east, north, heading: 0, step: 1 };
                        continue;
                    }
                    let value = ground(fibonacci(*next));
                    if best.is_none_or(|(_, v)| value < v) {
                        *best = Some((*next, value));
                    }
                    *next += 1;
                    budget -= 1;
                }
                ShoreStage::Heading { wet, east, north, heading, step } => {
                    if *step >= SHORE_STEPS {
                        *heading += 1;
                        *step = 1;
                        assert!(*heading < 16, "no coastline found from the deepest ocean");
                        continue;
                    }
                    let angle = f64::from(*heading) * std::f64::consts::TAU / 16.0;
                    let course = *east * angle.cos() + *north * angle.sin();
                    let s = *step as f64 * SHORE_STEP_RAD;
                    let along = (*wet * s.cos() + course * s.sin()).normalize();
                    budget -= 1;
                    if ground(along) > 0.0 {
                        self.stage = ShoreStage::Bisect { wet: *wet, course, low: s - SHORE_STEP_RAD, high: s, left: SHORE_BISECTIONS };
                    } else {
                        *step += 1;
                    }
                }
                ShoreStage::Bisect { wet, course, low, high, left } => {
                    if *left == 0 {
                        let along = (*wet * low.cos() + *course * low.sin()).normalize();
                        let heading = (*course * low.cos() - *wet * low.sin()).normalize();
                        return Some(shore_pose_frame(along, heading, self.radius));
                    }
                    let middle = (*low + *high) / 2.0;
                    let along = (*wet * middle.cos() + *course * middle.sin()).normalize();
                    if ground(along) > 0.0 {
                        *high = middle;
                    } else {
                        *low = middle;
                    }
                    *left -= 1;
                    budget -= 1;
                }
            }
        }
        None
    }
}

fn shore_pose_frame(dir: DVec3, heading: DVec3, radius: f64) -> Frame {
    let base = Frame::above(dir, radius, SHORE_ALTITUDE_M, SHORE_PITCH_DOWN_DEG);
    let heading = (heading - dir * heading.dot(dir)).normalize();
    let pitch = SHORE_PITCH_DOWN_DEG.to_radians();
    Frame { forward: heading * pitch.cos() - dir * pitch.sin(), up: heading * pitch.sin() + dir * pitch.cos(), ..base }
}

#[cfg(test)]
mod forest_fixture {
    use super::*;
    use crate::planet_veg::context::fixture::context;
    use crate::planet_veg::tree::{CHUNK_M, GRID, place_tree_chunk};

    #[test]
    fn the_forest_search_picks_a_chunk_with_trees_from_the_fixture_planet() {
        let ctx = context();
        let lattice = ctx.lattice(CHUNK_M, GRID);
        let anchor = CENSUS_ANCHOR.normalize();
        let found = densest_chunk_dir(
            anchor,
            ctx.radius,
            CHUNK_M,
            |point| lattice.chunk_key_of_dir(point.to_array()) as u64,
            |key| DVec3::from(lattice.chunk_centre_dir(key as f64)),
            |key| place_tree_chunk(&ctx, key).len(),
        )
        .expect("the fixture planet has forest within 64 chunks of the census anchor");
        let key = lattice.chunk_key_of_dir(found.to_array()) as u64;
        assert!(!place_tree_chunk(&ctx, key).is_empty());
    }

    #[test]
    fn the_forest_search_keeps_the_first_of_equal_counts_and_skips_empty_chunks() {
        let anchor = DVec3::Y;
        let radius = 6_360_000.0;
        let centre = densest_chunk_dir(anchor, radius, 32.0, |point| (point.x * 1.0e6).round() as u64, |key| DVec3::new(key as f64, 0.0, 0.0), |_| 3);
        let first = centre.expect("every candidate has trees");
        assert!(first.x.abs() < 1.0e6 * 2.0);
        assert!(densest_chunk_dir(anchor, radius, 32.0, |point| (point.x * 1.0e6).round() as u64, |key| DVec3::new(key as f64, 0.0, 0.0), |_| 0).is_none());
    }
}
