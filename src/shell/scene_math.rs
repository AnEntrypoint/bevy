use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::{Quat, Vec2, Vec3};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

use super::seam::Terrain;

const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
const TILE_UNITS: f32 = 128.0;

pub const MODEL_FALLBACK_SIZE: f32 = 1.8;
pub const HERO_DRAW_SCALE: f32 = 1.5;
pub const CAMERA_DISTANCE: f32 = 1650.0 / TILE_UNITS;
pub const CAMERA_MIN_DISTANCE: f32 = 1500.0 / TILE_UNITS;
pub const CAMERA_MAX_DISTANCE: f32 = 3000.0 / TILE_UNITS;
pub const CAMERA_ZOOM_STEP: f32 = 150.0 / TILE_UNITS;
pub const CAMERA_PITCH: f32 = 56.0 * PI / 180.0;
pub const CAMERA_FOV_Y: f32 = 70.0 * PI / 180.0;
pub const CAMERA_FAR: f32 = 800.0;
pub const PAN_PX_PER_S: f32 = 500.0;
pub const EDGE_PX: f32 = 16.0;
pub const TURN_RATE: f32 = 10.0;
const MOVE_EPS: f32 = 1e-4;
const TELEPORT_CELLS: f32 = 2.0;

pub const PROP_TINTS: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [0.88, 0.92, 0.98], [1.08, 1.02, 0.9], [0.94, 1.05, 0.96]];

const PROP_MODELS: [(&str, &str); 52] = [
    ("banner_tutorial_orc", "banner-tutorial-orc"),
    ("blocks_ruined", "blocks-ruined"),
    ("brazier_skull", "brazier-skull"),
    ("broken_column", "broken-column"),
    ("campfire_stand", "campfire-stand-skinned"),
    ("cart_high", "cart-high-skinned"),
    ("cattail", "cattail"),
    ("catwalk_junction", "catwalk-junction-skinned"),
    ("cauldron_with_heads", "cauldron-with-heads"),
    ("coffin", "coffin-skinned"),
    ("corpse_impaled", "corpse-impaled"),
    ("crypt", "crypt-skinned"),
    ("debris_wood", "debris-wood-skinned"),
    ("depot", "depot-skinned"),
    ("fence", "fence-skinned"),
    ("fire_pit", "fire-pit"),
    ("fire_pit_with_pig", "fire-pit-with-pig"),
    ("fish", "fish-skinned"),
    ("fish_green", "fish-green"),
    ("fish_school", "fish-school"),
    ("fissure", "fissure"),
    ("flowers", "flowers"),
    ("grass_large", "grass-large-skinned"),
    ("grave", "grave-skinned"),
    ("grave_peasant", "grave-peasant"),
    ("iron_fence_border_gate", "iron-fence-border-gate-skinned"),
    ("lily_pad", "lily-pad"),
    ("lily_pads_floating", "lily-pads-floating"),
    ("ltrc", "ltrc"),
    ("mushrooms", "mushrooms"),
    ("patch_dirt", "patch-dirt-skinned"),
    ("pillar-rock-1-skinned", "pillar-rock-1-skinned"),
    ("pillar-rock-2-skinned", "pillar-rock-2-skinned"),
    ("pillar-rock-3-skinned", "pillar-rock-3-skinned"),
    ("pillar-rock-4-skinned", "pillar-rock-4-skinned"),
    ("pillar-rock-5-skinned", "pillar-rock-5-skinned"),
    ("pillar-rock-6-skinned", "pillar-rock-6-skinned"),
    ("post_lantern", "post-lantern"),
    ("post_sign", "post-sign"),
    ("remains_scorched", "remains-scorched"),
    ("rock", "rock-skinned"),
    ("rocks", "rocks-skinned"),
    ("rowboat_destroyed", "rowboat-destroyed"),
    ("secret_depot", "secret-depot-skinned"),
    ("ship_destroyed", "ship-destroyed"),
    ("side_depot", "depot-skinned"),
    ("skull_pile", "skull-pile"),
    ("standard", "standard"),
    ("tombstone", "tombstone"),
    ("torch", "torch"),
    ("torch_glowing", "torch-glowing"),
    ("tree", "tall-tree-skinned"),
];

pub fn prop_model(kind: &str) -> Option<&'static str> {
    PROP_MODELS.iter().find(|(name, _)| *name == kind).map(|(_, model)| *model)
}

pub fn unpack(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if !bytes.starts_with(&ZSTD_MAGIC) {
        return Ok(bytes);
    }
    let mut unpacking = Unpacking::new(&bytes)?;
    while unpacking.step()? {}
    Ok(unpacking.out)
}

pub struct Unpacking<'a> {
    source: &'a [u8],
    decoder: Option<FrameDecoder>,
    pub out: Vec<u8>,
}

impl<'a> Unpacking<'a> {
    pub fn new(mut source: &'a [u8]) -> Result<Unpacking<'a>, String> {
        if !source.starts_with(&ZSTD_MAGIC) {
            return Ok(Unpacking { source, decoder: None, out: source.to_vec() });
        }
        let mut decoder = FrameDecoder::new();
        decoder.init(&mut source).map_err(|e| e.to_string())?;
        Ok(Unpacking { source, decoder: Some(decoder), out: Vec::new() })
    }

    pub fn step(&mut self) -> Result<bool, String> {
        let Some(decoder) = &mut self.decoder else { return Ok(false) };
        if !decoder.is_finished() {
            decoder.decode_blocks(&mut self.source, BlockDecodingStrategy::UptoBlocks(1)).map_err(|e| e.to_string())?;
        }
        self.out.extend(decoder.collect().unwrap_or_default());
        Ok(!decoder.is_finished())
    }
}

pub struct ModelSizes(BTreeMap<String, f32>);

impl ModelSizes {
    pub fn parse(json: &str) -> Result<ModelSizes, String> {
        serde_json::from_str(json).map(ModelSizes).map_err(|e| e.to_string())
    }

    pub fn of(&self, model: &str) -> f32 {
        self.0.get(model).copied().filter(|size| *size > 0.0).unwrap_or(MODEL_FALLBACK_SIZE)
    }

    pub fn names(&self, model: &str) -> bool {
        self.0.contains_key(model)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f32,
    pub offset: Vec3,
    pub height: f32,
}

pub fn fit(min: Vec3, max: Vec3, size: f32) -> Fit {
    let span = max - min;
    let wide = span.x.max(span.z);
    let scale = size / if wide > 0.0 { wide } else { 1.0 };
    let offset = Vec3::new(-(min.x + max.x) / 2.0, -min.y, -(min.z + max.z) / 2.0) * scale;
    Fit { scale, offset, height: span.y * scale }
}

pub fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

pub fn target_yaw(heading: Option<f32>, step: Vec2, kept: f32) -> f32 {
    match heading {
        Some(heading) => wrap_angle(FRAC_PI_2 - heading),
        None if step.length() > MOVE_EPS => step.x.atan2(step.y),
        None => kept,
    }
}

pub fn turn_toward(yaw: f32, target: f32, dt: f32) -> f32 {
    let left = wrap_angle(target - yaw);
    if left.abs() < 1e-4 {
        return yaw;
    }
    wrap_angle(yaw + left * (dt * TURN_RATE).min(1.0))
}

pub fn between_ticks(from: Vec2, to: Vec2, share: f32) -> Vec2 {
    if from.distance(to) > TELEPORT_CELLS {
        return to;
    }
    from.lerp(to, share.clamp(0.0, 1.0))
}

fn unit_hash(n: u32) -> f32 {
    let mut h = n;
    h = (h ^ (h >> 16)).wrapping_mul(0x45d9f3b);
    h = (h ^ (h >> 16)).wrapping_mul(0x45d9f3b);
    (f64::from(h ^ (h >> 16)) / 4_294_967_296.0) as f32
}

pub fn placement_hash(x: i32, y: i32, salt: u32) -> f32 {
    unit_hash((x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ salt.wrapping_mul(0xc2b2_ae3d))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropPose {
    pub at: Vec2,
    pub yaw: f32,
    pub scale: f32,
    pub tint: usize,
}

pub fn prop_pose(x: i32, y: i32, rotation: i32, scale: i32) -> PropPose {
    PropPose {
        at: Vec2::new(x as f32, y as f32) / 1000.0,
        yaw: (rotation as f32 / 1000.0 + placement_hash(x, y, 1)) * TAU,
        scale: if scale > 0 { scale as f32 / 1000.0 } else { 1.0 },
        tint: ((placement_hash(x, y, 3) * PROP_TINTS.len() as f32) as usize).min(PROP_TINTS.len() - 1),
    }
}

pub fn cell_to_world(terrain: &Terrain, x: f32, y: f32) -> Vec3 {
    Vec3::new(x, ground_level(terrain, x, y), y)
}

fn ground_level(terrain: &Terrain, x: f32, y: f32) -> f32 {
    if terrain.w == 0 || terrain.h == 0 {
        return 0.0;
    }
    let step = terrain.height_step as f32 / 1000.0;
    let level = |cx: i64, cy: i64| {
        let (cx, cy) = (cx.clamp(0, terrain.w as i64 - 1) as usize, cy.clamp(0, terrain.h as i64 - 1) as usize);
        f32::from(terrain.heights.get(cy * terrain.w + cx).copied().unwrap_or(0)) * step
    };
    let (across, down) = (x - 0.5, y - 0.5);
    let (cx, cy) = (across.floor(), down.floor());
    let (fx, fy) = (across - cx, down - cy);
    let (cx, cy) = (cx as i64, cy as i64);
    let top = level(cx, cy) * (1.0 - fx) + level(cx + 1, cy) * fx;
    let bottom = level(cx, cy + 1) * (1.0 - fx) + level(cx + 1, cy + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

pub fn camera_eye(target: Vec3, distance: f32) -> Vec3 {
    target + Vec3::new(0.0, CAMERA_PITCH.sin(), CAMERA_PITCH.cos()) * distance
}

pub fn camera_rotation() -> Quat {
    Quat::from_rotation_x(-CAMERA_PITCH)
}

pub fn clamp_distance(distance: f32) -> f32 {
    distance.clamp(CAMERA_MIN_DISTANCE, CAMERA_MAX_DISTANCE)
}

pub fn zoomed(distance: f32, wheel_steps: f32) -> f32 {
    clamp_distance(distance - wheel_steps * CAMERA_ZOOM_STEP)
}

pub fn event_distance(current: f32, zoom: f64) -> f32 {
    if zoom == 1.0 || zoom <= 0.0 {
        return clamp_distance(current);
    }
    clamp_distance(CAMERA_DISTANCE / zoom as f32)
}

pub fn cells_per_pixel(distance: f32, viewport_height: f32) -> f32 {
    2.0 * distance * (CAMERA_FOV_Y / 2.0).tan() / viewport_height.max(1.0)
}

pub fn clamp_centre(centre: Vec2, map: Vec2) -> Vec2 {
    centre.clamp(Vec2::ZERO, map.max(Vec2::ZERO))
}

pub fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 { 2.0 * t * t } else { 1.0 - 2.0 * (1.0 - t) * (1.0 - t) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraMove {
    pub from: (Vec2, f32),
    pub to: (Vec2, f32),
    pub elapsed: f32,
    pub seconds: f32,
}

impl CameraMove {
    pub fn step(&mut self, dt: f32) -> (Vec2, f32) {
        self.elapsed += dt;
        let share = if self.seconds > 0.0 { (self.elapsed / self.seconds).min(1.0) } else { 1.0 };
        let eased = ease_in_out(share);
        (self.from.0.lerp(self.to.0, eased), self.from.1 + (self.to.1 - self.from.1) * eased)
    }

    pub fn done(&self) -> bool {
        self.elapsed >= self.seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_engine::adapter::load_native;

    const SIZES: &str = include_str!("../../testdata/moba/prop_sizes.json");

    fn worlds() -> [jayzee_engine::world::EngineWorld; 2] {
        [
            load_native(include_bytes!("../../testdata/moba/moba.osdt"), include_str!("../../testdata/moba/attr_rules.txt"), 1024).expect("moba loads"),
            load_native(include_bytes!("../../testdata/bota/bota.osdt"), include_str!("../../testdata/bota/attr_rules.txt"), 1024).expect("bota loads"),
        ]
    }

    #[test]
    fn every_prop_kind_the_packs_place_names_a_model_with_a_size() {
        let sizes = ModelSizes::parse(SIZES).expect("sizes parse");
        for world in worlds() {
            assert!(!world.props.is_empty());
            for prop in &world.props {
                let kind = &world.cat.names.prop_kinds[usize::from(prop.kind)];
                let model = prop_model(kind).unwrap_or_else(|| panic!("prop kind {kind} names no model"));
                assert!(sizes.names(model), "{model} has no size");
            }
        }
    }

    #[test]
    fn a_model_without_a_size_gets_the_fallback() {
        let sizes = ModelSizes::parse(SIZES).expect("sizes parse");
        assert_eq!(sizes.of("ancient-of-war-lowpoly"), 6.454);
        assert_eq!(sizes.of("no-such-model"), MODEL_FALLBACK_SIZE);
    }

    #[test]
    fn a_fitted_model_is_centred_stands_on_the_ground_and_spans_its_size() {
        let (min, max) = (Vec3::new(-1.0, -2.0, 3.0), Vec3::new(3.0, 6.0, 5.0));
        let fit = fit(min, max, 2.0);
        assert_eq!(fit.scale, 0.5);
        let placed = |p: Vec3| p * fit.scale + fit.offset;
        assert_eq!(placed(min), Vec3::new(-1.0, 0.0, -0.5));
        assert_eq!(placed(max), Vec3::new(1.0, 4.0, 0.5));
        assert_eq!(fit.height, 4.0);
    }

    #[test]
    fn zstd_models_unpack_and_plain_ones_pass_unchanged() {
        let plain = b"glTF and more bytes glTF and more bytes".to_vec();
        let packed = ruzstd::encoding::compress_to_vec(plain.as_slice(), ruzstd::encoding::CompressionLevel::Fastest);
        assert!(packed.starts_with(&ZSTD_MAGIC));
        assert_eq!(unpack(packed).expect("unpacks"), plain);
        assert_eq!(unpack(plain.clone()).expect("passes"), plain);
        assert!(unpack(ZSTD_MAGIC.to_vec()).is_err(), "a cut file is an error");
    }

    #[test]
    fn a_large_model_unpacks_in_many_short_steps() {
        let plain: Vec<u8> = (0..600_000u32).map(|at| (at.wrapping_mul(2_654_435_761) >> (at % 19)) as u8).collect();
        let packed = ruzstd::encoding::compress_to_vec(plain.as_slice(), ruzstd::encoding::CompressionLevel::Fastest);
        let mut unpacking = Unpacking::new(&packed).expect("a zstd file");
        let mut steps = 1;
        while unpacking.step().expect("a whole block") {
            steps += 1;
        }
        assert!(steps >= 4, "{steps} steps");
        assert_eq!(unpacking.out, plain);
        assert!(unpack(packed[..packed.len() / 2].to_vec()).is_err(), "half a file is an error");
    }

    #[test]
    fn a_model_faces_its_heading_and_else_the_way_it_moves() {
        let forward = |yaw: f32| Quat::from_rotation_y(yaw) * Vec3::Z;
        for heading in [0.0f32, 0.7, 2.0, 4.5] {
            let facing = forward(target_yaw(Some(heading), Vec2::ZERO, 0.0));
            assert!(facing.distance(Vec3::new(heading.cos(), 0.0, heading.sin())) < 1e-5, "{heading}: {facing}");
        }
        assert!(forward(target_yaw(None, Vec2::new(-1.0, 0.0), 0.0)).distance(Vec3::NEG_X) < 1e-5);
        assert_eq!(target_yaw(None, Vec2::ZERO, 1.25), 1.25, "a still unit keeps its facing");
    }

    #[test]
    fn a_turn_takes_the_short_way_and_settles() {
        let mut yaw = 3.0;
        let first = turn_toward(yaw, -3.0, 0.016);
        assert!(first > 3.0 || first < -3.0, "crosses the half turn: {first}");
        for _ in 0..200 {
            yaw = turn_toward(yaw, -3.0, 0.016);
        }
        assert!(wrap_angle(yaw + 3.0).abs() < 1e-3);
    }

    #[test]
    fn a_unit_slides_between_ticks_and_a_teleport_does_not() {
        assert_eq!(between_ticks(Vec2::ZERO, Vec2::new(0.4, 0.0), 0.5), Vec2::new(0.2, 0.0));
        assert_eq!(between_ticks(Vec2::ZERO, Vec2::new(0.4, 0.0), 3.0), Vec2::new(0.4, 0.0), "a late tick does not overshoot");
        assert_eq!(between_ticks(Vec2::ZERO, Vec2::new(40.0, 0.0), 0.1), Vec2::new(40.0, 0.0));
    }

    #[test]
    fn placement_is_stable_and_spreads_over_the_tints() {
        let mut used = [0usize; 4];
        for i in 0..400 {
            let pose = prop_pose(i * 1000 + 500, i * 700, 0, 0);
            assert_eq!(pose, prop_pose(i * 1000 + 500, i * 700, 0, 0));
            assert_eq!(pose.scale, 1.0);
            used[pose.tint] += 1;
        }
        assert!(used.iter().all(|&n| n > 40), "{used:?}");
        assert!((prop_pose(1000, 2000, 250, 500).yaw - prop_pose(1000, 2000, 0, 500).yaw - FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn a_cell_stands_at_its_level_and_a_point_between_two_cells_lies_between_them() {
        let terrain = Terrain { w: 2, h: 1, heights: vec![0, 4], height_step: 500, ..Default::default() };
        assert_eq!(cell_to_world(&terrain, 0.5, 0.5), Vec3::new(0.5, 0.0, 0.5));
        assert_eq!(cell_to_world(&terrain, 1.5, 0.5), Vec3::new(1.5, 2.0, 0.5));
        assert_eq!(cell_to_world(&terrain, 1.0, 0.5).y, 1.0);
        assert_eq!(cell_to_world(&terrain, 9.0, -3.0).y, 2.0, "past the edge the edge cell holds");
        assert_eq!(cell_to_world(&Terrain::default(), 3.0, 4.0), Vec3::new(3.0, 0.0, 4.0));
    }

    #[test]
    fn the_camera_looks_at_its_centre_and_zoom_stays_in_range() {
        let target = Vec3::new(10.0, 1.0, 20.0);
        let eye = camera_eye(target, CAMERA_DISTANCE);
        assert!((camera_rotation() * Vec3::NEG_Z).distance((target - eye).normalize()) < 1e-5);
        assert_eq!(zoomed(CAMERA_DISTANCE, 100.0), CAMERA_MIN_DISTANCE);
        assert_eq!(zoomed(CAMERA_DISTANCE, -100.0), CAMERA_MAX_DISTANCE);
        assert_eq!(event_distance(15.0, 1.0), 15.0);
        assert_eq!(event_distance(15.0, 0.75), CAMERA_DISTANCE / 0.75);
    }

    #[test]
    fn a_camera_event_ends_on_its_target() {
        let mut shot = CameraMove { from: (Vec2::ZERO, 12.0), to: (Vec2::new(8.0, 4.0), 20.0), elapsed: 0.0, seconds: 1.0 };
        assert_eq!(shot.step(0.5), (Vec2::new(4.0, 2.0), 16.0));
        assert!(!shot.done());
        assert_eq!(shot.step(0.75), (Vec2::new(8.0, 4.0), 20.0));
        assert!(shot.done());
        let mut cut = CameraMove { seconds: 0.0, elapsed: 0.0, ..shot };
        assert_eq!(cut.step(0.0), (Vec2::new(8.0, 4.0), 20.0), "no duration is a cut");
        assert!(cut.done());
    }
}
