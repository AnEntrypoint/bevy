use bevy::prelude::{GlobalTransform, Resource, Transform, Vec3};

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MapFrame(Transform);

impl MapFrame {
    pub fn new(map_in_world: Transform) -> MapFrame {
        MapFrame(Transform { translation: map_in_world.translation, rotation: map_in_world.rotation.normalize(), scale: Vec3::ONE })
    }

    pub fn transform(&self) -> Transform {
        self.0
    }

    pub fn to_world(&self, on_map: Vec3) -> Vec3 {
        self.0.rotation * on_map + self.0.translation
    }

    pub fn to_map(&self, in_world: Vec3) -> Vec3 {
        self.0.rotation.inverse() * (in_world - self.0.translation)
    }

    pub fn place(&self, on_map: Transform) -> Transform {
        Transform { translation: self.to_world(on_map.translation), rotation: (self.0.rotation * on_map.rotation).normalize(), scale: on_map.scale }
    }

    pub fn unplace(&self, in_world: Transform) -> Transform {
        Transform { translation: self.to_map(in_world.translation), rotation: (self.0.rotation.inverse() * in_world.rotation).normalize(), scale: in_world.scale }
    }
}

pub fn on_map(frame: Option<&MapFrame>, in_world: &GlobalTransform) -> GlobalTransform {
    frame.map_or(*in_world, |frame| GlobalTransform::from(frame.unplace(in_world.compute_transform())))
}

#[cfg(test)]
pub(super) mod tests {
    use bevy::camera::{CameraProjection, ComputedCameraValues, PerspectiveProjection, RenderTargetInfo};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::heightfield::Heightfield;

    use super::*;
    use crate::games::moba::witness::{BOTA, MOBA};
    use crate::shell::fx_view::Projector;
    use crate::shell::pick3d::{pick, Ground};
    use crate::shell::scene_math::{camera_eye, camera_rotation, CAMERA_DISTANCE, CAMERA_FAR, CAMERA_FOV_Y, CAMERA_MAX_DISTANCE, CAMERA_MIN_DISTANCE};

    const SIDE: usize = 64;
    const SCREEN: Vec2 = Vec2::new(1280.0, 720.0);

    fn field(height: impl Fn(f32, f32) -> f32) -> Ground {
        let corners = (0..=SIDE).flat_map(|z| (0..=SIDE).map(move |x| (x as f32, z as f32))).map(|(x, z)| height(x, z)).collect();
        Ground::new(Heightfield { w: SIDE, h: SIDE, corners })
    }

    pub fn hills() -> Ground {
        field(|x, z| 0.8 * (x * 0.3).sin() * (z * 0.2).cos())
    }

    fn tilted() -> MapFrame {
        MapFrame::new(Transform::from_xyz(-140.0, 3.5, 88.0).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.7, -1.9, 0.4)))
    }

    fn frames() -> [Option<MapFrame>; 2] {
        [None, Some(tilted())]
    }

    fn camera() -> Camera {
        let projection = PerspectiveProjection { fov: CAMERA_FOV_Y, far: CAMERA_FAR, aspect_ratio: SCREEN.x / SCREEN.y, ..default() };
        Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo { physical_size: SCREEN.as_uvec2(), scale_factor: 1.0 }),
                ..default()
            },
            ..default()
        }
    }

    fn looking_at(ground: &Ground, centre: Vec2) -> Transform {
        let target = Vec3::new(centre.x, ground.field.at(centre.x, centre.y), centre.y);
        Transform::from_translation(camera_eye(target, CAMERA_DISTANCE)).with_rotation(camera_rotation())
    }

    pub fn page(ground: Ground, centre: Vec2, frame: Option<MapFrame>) -> World {
        let mut world = World::new();
        let view = looking_at(&ground, centre);
        let view = frame.map_or(view, |frame| frame.place(view));
        world.spawn((Camera3d::default(), camera(), view, GlobalTransform::from(view)));
        world.insert_resource(ground);
        if let Some(frame) = frame {
            world.insert_resource(frame);
        }
        world
    }

    fn pick_at(world: &mut World, pixel: Vec2) -> Option<(f32, f32)> {
        world
            .run_system_once(move |cameras: Query<(&Camera, &GlobalTransform)>, ground: Res<Ground>, frame: Option<Res<MapFrame>>| {
                let (camera, at) = cameras.single().expect("one camera");
                let ray = camera.viewport_to_world(&on_map(frame.as_deref(), at), pixel).expect("a ray under the pixel");
                pick(&ground, ray.origin, *ray.direction, std::iter::empty()).ground
            })
            .expect("the pick runs")
    }

    fn pixel_of(world: &mut World, at: Vec2) -> Option<Vec2> {
        world.run_system_once(move |projector: Projector| projector.pixel(at.x, at.y, 0.0)).expect("the projector runs")
    }

    fn view_box(world: &mut World, centre: Vec2) -> (Vec2, Vec2) {
        world.run_system_once(move |projector: Projector| projector.view_box(centre)).expect("the projector runs").expect("the camera sees the map")
    }

    #[test]
    fn the_widest_screen_sees_no_ground_past_the_full_detail_at_any_zoom() {
        const WIDEST: f32 = 32.0 / 9.0;
        const HIGHEST_GROUND_OVER_SEA_M: f32 = 6.5;
        for distance in [CAMERA_MIN_DISTANCE, CAMERA_DISTANCE, CAMERA_MAX_DISTANCE] {
            let height = camera_eye(Vec3::ZERO, distance).y + HIGHEST_GROUND_OVER_SEA_M;
            let half = (CAMERA_FOV_Y / 2.0).tan();
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let ray = camera_rotation() * Vec3::new(x * half * WIDEST, y * half, -1.0);
                assert!(ray.y < 0.0, "the screen shows the horizon");
                let reach = ray.xz().length() / -ray.y * height;
                assert!(f64::from(reach) < jayzee_planet::map_place::DETAIL_WITHIN_M, "the ground {reach} m away is in view at distance {distance}");
            }
        }
    }

    #[test]
    fn a_point_and_a_pose_go_to_the_world_and_come_back() {
        let frame = tilted();
        for point in [Vec3::ZERO, Vec3::new(327.0, 0.0, 327.0), Vec3::new(12.5, 3.0, 300.25)] {
            assert!(frame.to_map(frame.to_world(point)).distance(point) < 1e-3, "{point}");
            assert!(frame.to_world(point).distance(point) > 10.0, "the frame moves {point}");
        }
        let pose = Transform::from_xyz(5.0, 2.0, 9.0).with_rotation(Quat::from_rotation_y(0.8)).with_scale(Vec3::splat(1.5));
        let back = frame.unplace(frame.place(pose));
        assert!(back.translation.distance(pose.translation) < 1e-3 && back.rotation.angle_between(pose.rotation) < 1e-3 && back.scale == pose.scale);
        let mover = frame.transform();
        assert!(mover.transform_point(Vec3::new(4.0, 1.0, 7.0)).distance(frame.to_world(Vec3::new(4.0, 1.0, 7.0))) < 1e-4, "children of the frame's transform land where the frame says");
    }

    #[test]
    fn both_maps_have_the_size_the_planet_is_cut_for() {
        for pack in [&MOBA, &BOTA] {
            let world = load_native(pack.image, pack.rules, 1024).expect("the pack loads");
            assert_eq!((world.grid.w, world.grid.h), (327, 327));
        }
    }

    #[test]
    fn without_a_frame_the_camera_is_untouched() {
        let at = GlobalTransform::from(Transform::from_xyz(3.0, 7.0, 1.0).with_rotation(camera_rotation()));
        assert_eq!(on_map(None, &at), at);
    }

    #[test]
    fn a_map_point_projects_to_a_pixel_that_picks_the_same_point_with_and_without_a_frame() {
        for frame in frames() {
            let mut world = page(hills(), Vec2::splat(32.0), frame);
            for at in [Vec2::new(32.0, 32.0), Vec2::new(27.5, 30.0), Vec2::new(38.0, 28.25), Vec2::new(33.0, 35.5)] {
                let pixel = pixel_of(&mut world, at).expect("the point is on the screen");
                let (x, y) = pick_at(&mut world, pixel).expect("the pixel meets the ground");
                assert!(Vec2::new(x, y).distance(at) < 0.03, "{at} came back as {x},{y} with {frame:?}");
            }
        }
    }

    #[test]
    fn the_four_corners_and_the_centre_pick_the_same_cells_in_either_frame() {
        let corners = [Vec2::ZERO, Vec2::new(SCREEN.x, 0.0), Vec2::new(0.0, SCREEN.y), SCREEN, SCREEN / 2.0];
        let centre = Vec2::new(32.0, 30.0);
        let [plain, placed] = frames().map(|frame| {
            let mut world = page(field(|_, _| 0.0), centre, frame);
            corners.map(|corner| pick_at(&mut world, corner).map(Vec2::from).expect("the corner looks at the map"))
        });
        for (a, b) in plain.iter().zip(&placed) {
            assert!(a.distance(*b) < 0.02, "{a} and {b}");
        }
        assert!(plain[4].distance(centre) < 0.02, "the middle of the screen is the camera's centre: {}", plain[4]);
        assert!(plain[0].x < plain[1].x && plain[2].x < plain[3].x, "right on the screen is east on the map");
        assert!(plain[0].y < plain[2].y && plain[1].y < plain[3].y, "down the screen is south on the map");
    }

    #[test]
    fn the_minimap_frame_is_the_ground_the_corners_pick() {
        for frame in frames() {
            let centre = Vec2::new(32.0, 30.0);
            let mut world = page(field(|_, _| 0.0), centre, frame);
            let picks = [Vec2::ZERO, Vec2::new(SCREEN.x, 0.0), Vec2::new(0.0, SCREEN.y), SCREEN].map(|corner| Vec2::from(pick_at(&mut world, corner).expect("the corner looks at the map")));
            let low = picks.into_iter().fold(Vec2::INFINITY, Vec2::min);
            let high = picks.into_iter().fold(Vec2::NEG_INFINITY, Vec2::max);
            let (from, to) = view_box(&mut world, centre);
            assert!(from.distance(low) < 0.03 && to.distance(high) < 0.03, "the minimap shows {from}..{to}, the screen {low}..{high}, with {frame:?}");
        }
    }
}
