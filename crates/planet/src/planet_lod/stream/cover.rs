use super::{NOT_SELECTED, Source, Streamer, patch_area};
use crate::planet_lod::atlas::InstanceTable;
use crate::planet_lod::dug::DugGround;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_sky::sky::SkyCovered;
use bevy::math::DVec3;
use bevy::prelude::*;

const FACES: u64 = 6;
const SPREAD_SHARE: f64 = 0.75;
const CHORD_SHARE: f64 = 0.2;
const ROUNDING_M: f64 = 1.0;
const EYE_CLEARANCE_M: f64 = 1.0;
const FIRST_REACH_M: f64 = 64.0;
const REACH_STEP: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
struct CoverPatch {
    centre: DVec3,
    spread: f64,
    low: f64,
    high: f64,
}

impl CoverPatch {
    fn new(centre_dir: DVec3, size: f64, radius: f64, low: f64, high: f64) -> Self {
        let sag = (CHORD_SHARE * size).powi(2) / (8.0 * radius) + ROUNDING_M;
        Self { centre: centre_dir * radius, spread: size * SPREAD_SHARE, low: low - sag, high }
    }

    fn meets(&self, eye: DVec3, reach: f64) -> bool {
        (self.centre - eye).length() <= reach + self.spread + self.low.abs().max(self.high.abs())
    }
}

#[derive(Resource, Default)]
pub(super) struct GroundCover {
    version: Option<u64>,
    whole: bool,
    patches: Vec<CoverPatch>,
}

impl GroundCover {
    fn follow(&mut self, streamer: &Streamer, radius: f64) {
        if self.version == Some(streamer.cut_version) {
            return;
        }
        self.version = Some(streamer.cut_version);
        self.patches.clear();
        let mut area = 0u64;
        let mut in_atlas = true;
        for item in streamer.live.ordered.iter().filter(|item| item.shown) {
            let Some(patch) = streamer.live.patches.get(&item.key) else { continue };
            area = area.saturating_add(patch_area(item.key.level));
            in_atlas &= patch.drawn.is_none();
            let leaf = item.leaf as usize;
            let known = item.leaf != NOT_SELECTED && streamer.leaves.get(leaf) == Some(&item.key);
            let centre = if known { streamer.leaf_centres[leaf] } else { item.key.centre_dir() };
            self.patches.push(CoverPatch::new(centre, item.key.size_m(radius), radius, f64::from(patch.min_elevation), f64::from(patch.max_elevation)));
        }
        self.whole = in_atlas && area == FACES * patch_area(0);
    }
}

fn distance_down_to(eye: DVec3, ray: DVec3, radius: f64) -> Option<f64> {
    let toward = eye.dot(ray);
    let above = eye.length_squared() - radius * radius;
    let left = toward * toward - above;
    (above > 0.0 && toward < 0.0 && left > 0.0).then(|| -toward - left.sqrt())
}

fn hides_sky(patches: &[CoverPatch], radius: f64, eye: DVec3, corners: &[DVec3; 4], far: f64) -> bool {
    if corners.iter().any(|ray| distance_down_to(eye, *ray, radius).is_none_or(|distance| distance >= far)) {
        return false;
    }
    let foot = eye.normalize_or_zero() * radius;
    let below = patches.iter().filter(|patch| (patch.centre - foot).length() <= patch.spread).map(|patch| patch.high).fold(f64::NEG_INFINITY, f64::max);
    if !(below.is_finite() && eye.length() - radius > below + EYE_CLEARANCE_M) {
        return false;
    }
    let mut reach = FIRST_REACH_M.min(far);
    loop {
        let floor = patches.iter().filter(|patch| patch.meets(eye, reach)).map(|patch| patch.low).fold(f64::INFINITY, f64::min);
        if floor.is_finite() && corners.iter().all(|ray| distance_down_to(eye, *ray, radius + floor).is_some_and(|distance| distance < reach)) {
            return true;
        }
        if reach >= far {
            return false;
        }
        reach = (reach * REACH_STEP).min(far);
    }
}

fn corner_rays(clip_from_view: Mat4, rotation: Quat) -> Option<[DVec3; 4]> {
    let (across, up) = (f64::from(clip_from_view.x_axis.x), f64::from(clip_from_view.y_axis.y));
    let centred = clip_from_view.w_axis.w == 0.0 && clip_from_view.z_axis.x == 0.0 && clip_from_view.z_axis.y == 0.0;
    (centred && across > 0.0 && up > 0.0).then(|| [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| rotation.as_dquat() * DVec3::new(x / across, y / up, -1.0).normalize()))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cover_sky(
    streamer: Res<Streamer>,
    source: Res<Source>,
    origin: Res<FloatingOrigin>,
    instances: Option<Res<InstanceTable>>,
    dug: Option<Res<DugGround>>,
    camera: Query<(&Camera, &GlobalTransform, &Projection), With<Camera3d>>,
    mut cover: ResMut<GroundCover>,
    sky: Option<ResMut<SkyCovered>>,
) {
    let Some(mut sky) = sky else { return };
    let mut covered = || {
        let (Ok((camera, at, Projection::Perspective(perspective))), Some(instances)) = (camera.single(), instances.as_deref()) else { return false };
        if instances.is_morphing() || dug.as_deref().is_some_and(DugGround::holds_any) {
            return false;
        }
        let Some(corners) = corner_rays(camera.clip_from_view(), at.rotation()) else { return false };
        let radius = source.config.radius;
        let eye = origin.to_world(at.translation()) - source.centre;
        if corners.iter().any(|ray| distance_down_to(eye, *ray, radius).is_none()) {
            return false;
        }
        cover.follow(&streamer, radius);
        cover.whole && hides_sky(&cover.patches, radius, eye, &corners, f64::from(perspective.far))
    };
    let wanted = SkyCovered(covered());
    sky.set_if_neq(wanted);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_lod::quadtree::{QuadtreeConfig, select_leaves};
    use bevy::camera::{CameraProjection, PerspectiveProjection};

    const RADIUS: f64 = 63_600.0;
    const GAME_PITCH: f32 = 56.0 * std::f32::consts::PI / 180.0;
    const GAME_FOV: f32 = 70.0 * std::f32::consts::PI / 180.0;

    fn up() -> DVec3 {
        DVec3::new(0.3, 0.8, 0.5).normalize()
    }

    fn ground(eye: DVec3, low: f64, high: f64) -> Vec<CoverPatch> {
        let config = QuadtreeConfig { max_level: 13, ..QuadtreeConfig::reference(RADIUS, 720.0, 1.0) };
        select_leaves(&config, eye, eye.length() - RADIUS).into_iter().map(|key| CoverPatch::new(key.centre_dir(), key.size_m(RADIUS), RADIUS, low, high)).collect()
    }

    fn corners(pitch_down: f32, aspect_ratio: f32) -> [DVec3; 4] {
        let clip = PerspectiveProjection { fov: GAME_FOV, aspect_ratio, near: 0.1, far: 800.0, ..default() }.get_clip_from_view();
        let level = Quat::from_rotation_arc(Vec3::Y, up().as_vec3());
        corner_rays(clip, level * Quat::from_rotation_x(-pitch_down)).expect("a centred perspective view")
    }

    fn hidden(height: f64, pitch_down: f32, far: f64, low: f64) -> bool {
        let eye = up() * (RADIUS + height);
        hides_sky(&ground(eye, low, 3.0), RADIUS, eye, &corners(pitch_down, 16.0 / 9.0), far)
    }

    #[test]
    fn the_game_camera_sees_no_sky_at_either_end_of_its_zoom() {
        for distance in [11.72, 23.44] {
            assert!(hidden(3.0 + distance * f64::from(GAME_PITCH.sin()), GAME_PITCH, 800.0, -25.0), "zoom {distance}");
        }
    }

    #[test]
    fn a_view_with_a_ray_over_the_horizon_keeps_its_sky() {
        let half = GAME_FOV / 2.0;
        assert!(!hidden(20.0, 0.0, 800.0, 0.0));
        assert!(!hidden(20.0, half - 0.01, 254_400.0, 0.0), "the top edge looks level");
        assert!(hidden(20.0, half + 0.12, 254_400.0, 0.0), "the top edge looks 7 degrees down");
    }

    #[test]
    fn ground_past_the_far_plane_ground_too_deep_and_an_eye_in_the_ground_keep_the_sky() {
        assert!(!hidden(20.0, GAME_PITCH, 40.0, 0.0), "the far plane cuts the ground off");
        assert!(!hidden(20.0, GAME_PITCH, 800.0, -400.0), "a ray may pass over a deep pit up to the far plane");
        assert!(!hidden(3.5, GAME_PITCH, 800.0, 0.0), "the eye may stand below the ground's highest point");
    }

    #[test]
    fn no_sampled_pixel_of_a_covered_view_escapes_the_lowest_ground() {
        let (height, low) = (22.0, -25.0);
        assert!(hidden(height, GAME_PITCH, 800.0, low));
        let eye = up() * (RADIUS + height);
        let [bottom_left, bottom_right, top_left, top_right] = corners(GAME_PITCH, 16.0 / 9.0);
        for row in 0..=20 {
            for column in 0..=20 {
                let (s, t) = (f64::from(column) / 20.0, f64::from(row) / 20.0);
                let ray = bottom_left.lerp(bottom_right, s).lerp(top_left.lerp(top_right, s), t).normalize();
                assert!(distance_down_to(eye, ray, RADIUS + low).is_some_and(|distance| distance < 800.0));
            }
        }
    }
}
