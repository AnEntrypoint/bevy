use super::surface::{WaterFrame, WaterMaterial};
use crate::pipeline_budget::PipelineWarmth;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_lod::quadtree::NodeKey;
use crate::planet_veg::gpu::cull::frustum_planes;
use bevy::math::DVec3;
use bevy::prelude::*;

const TILE_REACH_SHARE: f64 = 0.75;
const WARM_FRAMES: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeaTile {
    centre: DVec3,
    reach: f64,
}

impl SeaTile {
    pub fn new(key: NodeKey, radius: f64, wave_margin_m: f64) -> Self {
        Self { centre: key.centre_dir() * radius, reach: key.size_m(radius) * TILE_REACH_SHARE + wave_margin_m }
    }
}

#[derive(Resource, Default)]
pub struct SeaTiles {
    tiles: Vec<SeaTile>,
    seen: usize,
}

impl SeaTiles {
    pub fn replace(&mut self, tiles: Vec<SeaTile>) {
        self.tiles = tiles;
    }

    pub fn any_in_view(&mut self, planes: &[Vec4; 6], local: impl Fn(DVec3) -> Vec3) -> bool {
        let meets = |tile: &SeaTile| {
            let centre = local(tile.centre).extend(1.0);
            planes.iter().all(|plane| plane.dot(centre) >= -(tile.reach as f32))
        };
        if self.tiles.get(self.seen).is_some_and(&meets) {
            return true;
        }
        let found = self.tiles.iter().position(meets);
        self.seen = found.unwrap_or(self.seen);
        found.is_some()
    }
}

#[derive(Component, Default)]
pub struct SeaMesh {
    warm_frames: u32,
    cut: bool,
}

impl SeaMesh {
    fn step(&mut self, cut: bool, compiling: bool, shown: bool, in_view: bool) -> Visibility {
        if std::mem::replace(&mut self.cut, cut) != cut {
            self.warm_frames = 0;
        }
        if shown && !compiling && self.warm_frames < WARM_FRAMES {
            self.warm_frames += 1;
        }
        if in_view || self.warm_frames < WARM_FRAMES { Visibility::Inherited } else { Visibility::Hidden }
    }
}

pub fn hide_unseen_sea(
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    origin: Res<FloatingOrigin>,
    frame: Res<WaterFrame>,
    warmth: Option<Res<PipelineWarmth>>,
    mut tiles: ResMut<SeaTiles>,
    mut seas: Query<(&mut SeaMesh, &mut Visibility, Has<MeshMaterial3d<WaterMaterial>>)>,
) {
    if seas.is_empty() {
        return;
    }
    let in_view = match camera.single() {
        Ok((camera, at)) => {
            let planes = frustum_planes(camera.clip_from_view() * at.to_matrix().inverse());
            tiles.any_in_view(&planes, |centre| origin.to_local(centre + frame.centre))
        }
        Err(_) => true,
    };
    let compiling = warmth.is_some_and(|warmth| warmth.left() > 0);
    for (mut sea, mut visibility, uncut) in &mut seas {
        let wanted = sea.step(!uncut, compiling, *visibility != Visibility::Hidden, in_view);
        visibility.set_if_neq(wanted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, PerspectiveProjection};

    const RADIUS: f64 = 63_600.0;
    const MARGIN_M: f64 = 10.0;
    const TILE: NodeKey = NodeKey { face: 4, level: 11, x: 900, y: 1500 };

    fn planes(eye: Vec3, toward: Vec3) -> [Vec4; 6] {
        let projection = PerspectiveProjection { fov: 1.2, aspect_ratio: 16.0 / 9.0, near: 0.1, far: 800.0, ..default() };
        let view = Transform::from_translation(eye).looking_to(toward, Vec3::Y);
        frustum_planes(projection.get_clip_from_view() * view.to_matrix().inverse())
    }

    fn sea(at: Vec3) -> (SeaTiles, impl Fn(DVec3) -> Vec3) {
        let tile = SeaTile::new(TILE, RADIUS, MARGIN_M);
        let mut tiles = SeaTiles::default();
        tiles.replace(vec![tile]);
        (tiles, move |centre| (centre - tile.centre).as_vec3() + at)
    }

    #[test]
    fn a_tile_is_in_view_until_no_point_of_it_and_its_waves_can_be() {
        let reach = SeaTile::new(TILE, RADIUS, MARGIN_M).reach as f32;
        let ahead = planes(Vec3::ZERO, Vec3::NEG_Z);
        let edge = (0.6f32.tan() * 16.0 / 9.0).atan();
        let beside = Vec3::new(edge.sin(), 0.0, -edge.cos()) * 400.0;
        let outward = Vec3::new(edge.cos(), 0.0, edge.sin());
        for (at, seen) in [(Vec3::new(0.0, 0.0, -200.0), true), (Vec3::new(0.0, 0.0, 200.0), false), (beside + outward * (reach - 0.5), true), (beside + outward * (reach + 0.5), false)] {
            let (mut tiles, local) = sea(at);
            assert_eq!(tiles.any_in_view(&ahead, local), seen, "a tile at {at}");
        }
        assert!(!SeaTiles::default().any_in_view(&ahead, |centre| centre.as_vec3()));
    }

    #[test]
    fn every_corner_of_a_tile_lies_within_its_reach() {
        for level in 0..14u8 {
            let last = (1u32 << level) - 1;
            for (x, y) in [(0, 0), (last, 0), (last / 2, last / 2), (last, last / 2)] {
                let key = NodeKey { face: 2, level, x, y };
                let tile = SeaTile::new(key, RADIUS, 0.0);
                for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.0), (0.0, 0.5)] {
                    let away = (key.dir(u, v) * RADIUS - tile.centre).length();
                    assert!(away <= tile.reach, "{key:?} reaches {away} m, not {}", tile.reach);
                }
            }
        }
    }

    #[test]
    fn an_unseen_sea_hides_only_once_its_pipelines_are_drawn_and_shows_at_once() {
        let mut sea = SeaMesh::default();
        for _ in 0..100 {
            assert_eq!(sea.step(false, true, true, false), Visibility::Inherited, "a compiling sea stays");
        }
        let hidden_after = (1..100).find(|_| sea.step(false, false, true, false) == Visibility::Hidden);
        assert_eq!(hidden_after, Some(WARM_FRAMES));
        assert_eq!(sea.step(false, false, false, true), Visibility::Inherited);
        assert_eq!(sea.step(false, false, true, false), Visibility::Hidden);
        assert_eq!(sea.step(true, false, false, false), Visibility::Inherited, "the material cut to the shore has pipelines of its own");
        assert_eq!(sea.step(true, false, true, false), Visibility::Inherited);
    }
}
