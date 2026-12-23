use super::player::Seen;
use super::tools::Tool;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const SIDES: usize = 20;
const CAP_RINGS: usize = 5;
pub(super) const THIGH_M: f32 = 0.43;
pub(super) const SHIN_M: f32 = 0.42;
pub(super) const UPPER_ARM_M: f32 = 0.29;
const FOREARM_M: f32 = 0.26;
pub(super) const HIP_SIDE_M: f32 = 0.092;
pub(super) const PELVIS_RISE_M: f32 = 0.02;
pub(super) const ANKLE_M: f32 = 0.035;
const TOE_M: f32 = 0.15;
const HEEL_M: f32 = 0.06;
const FLOATING_HIP_M: f32 = 0.9;
pub(super) const SHOULDER_M: Vec3 = Vec3::new(0.21, 0.43, 0.0);
pub(super) const NECK_M: Vec3 = Vec3::new(0.0, 0.5, 0.0);
const SHORT_CYCLE_M: f32 = 0.885;
const LONG_CYCLE_M: f32 = 2.3;
const STANCE_HASTE: f32 = 1.18;
const EVEN_STEP: f32 = 0.95;
const FULL_SPEED_MM_S: f64 = 2_600.0;

const SHIRTS: [[f32; 3]; 8] =
    [[0.85, 0.16, 0.1], [0.04, 0.42, 0.5], [0.93, 0.6, 0.06], [0.12, 0.45, 0.17], [0.55, 0.12, 0.42], [0.1, 0.2, 0.7], [0.9, 0.86, 0.74], [0.9, 0.3, 0.42]];
const SKINS: [[f32; 3]; 5] = [[0.62, 0.34, 0.21], [0.48, 0.25, 0.14], [0.33, 0.16, 0.09], [0.72, 0.44, 0.3], [0.2, 0.095, 0.05]];
const HAIRS: [[f32; 3]; 4] = [[0.022, 0.012, 0.008], [0.09, 0.045, 0.02], [0.2, 0.11, 0.04], [0.35, 0.2, 0.08]];

#[derive(Clone, Copy, Debug)]
pub struct Ring {
    pub along: f32,
    pub wide: f32,
    pub deep: f32,
}

const fn ring(along: f32, wide: f32, deep: f32) -> Ring {
    Ring { along, wide, deep }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cloth {
    Skin,
    Shirt,
    Shorts,
    Hair,
    Wood,
    Iron,
    Tin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joint {
    Trunk,
    Head,
    Thigh(usize),
    Shin(usize),
    Foot(usize),
    UpperArm(usize),
    Forearm(usize),
    Held(Tool),
}

pub struct Limb {
    pub joint: Joint,
    pub cloth: Cloth,
    pub rings: &'static [Ring],
    pub bow_m: Option<f32>,
}

const SPADE_SHAFT: [Ring; 5] = [ring(-0.62, 0.017, 0.017), ring(-0.2, 0.0155, 0.0155), ring(0.2, 0.0155, 0.0155), ring(0.36, 0.018, 0.018), ring(0.4, 0.05, 0.017)];
const SPADE_BLADE: [Ring; 6] = [ring(-0.95, 0.012, 0.0025), ring(-0.91, 0.062, 0.004), ring(-0.84, 0.093, 0.006), ring(-0.7, 0.1, 0.008), ring(-0.655, 0.085, 0.012), ring(-0.6, 0.021, 0.02)];
const AXE_SHAFT: [Ring; 5] = [ring(-0.13, 0.0145, 0.024), ring(-0.05, 0.0125, 0.018), ring(0.2, 0.012, 0.017), ring(0.48, 0.014, 0.021), ring(0.54, 0.016, 0.027)];
const TORCH_SHAFT: [Ring; 4] = [ring(-0.16, 0.014, 0.014), ring(0.1, 0.017, 0.017), ring(0.36, 0.021, 0.021), ring(0.42, 0.034, 0.034)];
pub const TORCH_TIP_M: f32 = 0.41;
const PAIL_RIM_M: f32 = -0.13;
const PAIL_BOW_M: f32 = 0.118;
const PAIL: [Ring; 14] = [
    ring(-0.4, 0.002, 0.002),
    ring(-0.4, 0.08, 0.08),
    ring(-0.4, 0.08, 0.08),
    ring(-0.145, 0.115, 0.115),
    ring(-0.145, 0.115, 0.115),
    ring(-0.145, 0.122, 0.122),
    ring(-0.145, 0.122, 0.122),
    ring(PAIL_RIM_M, 0.122, 0.122),
    ring(PAIL_RIM_M, 0.122, 0.122),
    ring(PAIL_RIM_M, 0.112, 0.112),
    ring(PAIL_RIM_M, 0.112, 0.112),
    ring(-0.392, 0.0765, 0.0765),
    ring(-0.392, 0.0765, 0.0765),
    ring(-0.392, 0.002, 0.002),
];
const PAIL_GRIP: [Ring; 17] = {
    let mut rings = [ring(0.0, 0.004, 0.004); 17];
    let mut index = 0;
    while index < 17 {
        rings[index].along = PAIL_BOW_M * FRAC_PI_2 * (index as f32 / 8.0 - 1.0);
        index += 1;
    }
    rings
};
const AXE_HEAD: [Ring; 5] = [ring(-0.045, 0.017, 0.028), ring(-0.01, 0.019, 0.026), ring(0.04, 0.0135, 0.03), ring(0.095, 0.006, 0.048), ring(0.125, 0.0012, 0.064)];

pub const LIMBS: [Limb; 8] = [
    Limb { joint: Joint::Held(Tool::Dig), cloth: Cloth::Wood, rings: &SPADE_SHAFT, bow_m: None },
    Limb { joint: Joint::Held(Tool::Dig), cloth: Cloth::Iron, rings: &SPADE_BLADE, bow_m: None },
    Limb { joint: Joint::Held(Tool::Chop), cloth: Cloth::Wood, rings: &AXE_SHAFT, bow_m: None },
    Limb { joint: Joint::Held(Tool::Chop), cloth: Cloth::Iron, rings: &AXE_HEAD, bow_m: None },
    Limb { joint: Joint::Held(Tool::Light), cloth: Cloth::Wood, rings: &TORCH_SHAFT, bow_m: None },
    Limb { joint: Joint::Held(Tool::Douse), cloth: Cloth::Tin, rings: &PAIL, bow_m: None },
    Limb { joint: Joint::Held(Tool::Douse), cloth: Cloth::Iron, rings: &PAIL_GRIP, bow_m: Some(PAIL_BOW_M) },
    Limb { joint: Joint::Held(Tool::Douse), cloth: Cloth::Wood, rings: &GRIP, bow_m: None },
];
const GRIP: [Ring; 2] = [ring(-0.014, 0.012, 0.035), ring(0.008, 0.012, 0.035)];

fn capped(rings: &[Ring]) -> Vec<Ring> {
    let end = |edge: Ring, side: f32| {
        let bulge = edge.wide.min(edge.deep) * 0.8;
        (1..=CAP_RINGS).map(move |step| {
            let turn = FRAC_PI_2 * step as f32 / CAP_RINGS as f32;
            let share = turn.cos().max(0.0);
            Ring { along: edge.along + side * bulge * turn.sin(), wide: edge.wide * share, deep: edge.deep * share }
        })
    };
    let (Some(first), Some(last)) = (rings.first(), rings.last()) else { return Vec::new() };
    let mut whole: Vec<Ring> = end(*first, -1.0).collect();
    whole.reverse();
    whole.extend_from_slice(rings);
    whole.extend(end(*last, 1.0));
    whole
}

fn bowed(p: Vec3, radius_m: f32) -> Vec3 {
    let turn = p.y / radius_m;
    let reach = radius_m - p.z;
    Vec3::new(p.x, PAIL_RIM_M + reach * turn.cos(), reach * turn.sin())
}

pub fn loft(rings: &[Ring], shaped: impl Fn(Vec3) -> Vec3) -> Mesh {
    let rings = capped(rings);
    let point = |row: usize, side: usize| {
        let turn = TAU * side as f32 / SIDES as f32;
        let ring = rings[row];
        shaped(Vec3::new(ring.wide * turn.cos(), ring.along, ring.deep * turn.sin()))
    };
    let last = rings.len() - 1;
    let middle = |row: usize| shaped(Vec3::Y * rings[row].along);
    let poles = [(middle(0) - middle(1)).normalize_or(Vec3::NEG_Y), (middle(last) - middle(last - 1)).normalize_or(Vec3::Y)];
    let mut positions = Vec::with_capacity(rings.len() * SIDES);
    let mut normals = Vec::with_capacity(rings.len() * SIDES);
    for row in 0..rings.len() {
        for side in 0..SIDES {
            let rise = point((row + 1).min(last), side) - point(row.saturating_sub(1), side);
            let round = point(row.clamp(1, last - 1), (side + 1) % SIDES) - point(row.clamp(1, last - 1), (side + SIDES - 1) % SIDES);
            let pole = if row == 0 { poles[0] } else { poles[1] };
            let normal = if row == 0 || row == last { pole } else { rise.cross(round).normalize_or(pole) };
            positions.push(point(row, side).to_array());
            normals.push(normal.to_array());
        }
    }
    let mut indices = Vec::with_capacity(last * SIDES * 6);
    for row in 0..last {
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            let [a, b, c, d] = [(row, side), (row + 1, side), (row, next), (row + 1, next)].map(|(row, side)| (row * SIDES + side) as u32);
            indices.extend([a, b, c, b, d, c]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices))
}

pub fn limb_mesh(limb: &Limb) -> Mesh {
    let mesh = loft(limb.rings, |point| limb.bow_m.map_or(point, |radius_m| bowed(point, radius_m)));
    match limb.joint {
        Joint::Held(Tool::Chop) if limb.cloth == Cloth::Iron => mesh.rotated_by(Quat::from_rotation_x(-FRAC_PI_2)).translated_by(Vec3::Y * 0.5),
        _ => mesh,
    }
}

pub fn dye(cloth: Cloth, who: u32) -> usize {
    match cloth {
        Cloth::Skin => (who.wrapping_mul(7) / 3) as usize % SKINS.len(),
        Cloth::Shirt | Cloth::Shorts => who as usize % SHIRTS.len(),
        Cloth::Hair => (who.wrapping_mul(5) / 2) as usize % HAIRS.len(),
        Cloth::Wood | Cloth::Iron | Cloth::Tin => 0,
    }
}

fn plain([r, g, b]: [f32; 3]) -> Color {
    Color::linear_rgb(r, g, b)
}

fn shorts([r, g, b]: [f32; 3]) -> Color {
    Color::linear_rgb(0.035 + r * 0.08, 0.07 + g * 0.08, 0.11 + b * 0.08)
}

pub fn material(cloth: Cloth, dye: usize) -> StandardMaterial {
    let (base_color, perceptual_roughness, metallic) = match cloth {
        Cloth::Skin => (plain(SKINS[dye]), 0.62, 0.0),
        Cloth::Shirt => (plain(SHIRTS[dye]), 0.88, 0.0),
        Cloth::Shorts => (shorts(SHIRTS[dye]), 0.9, 0.0),
        Cloth::Hair => (plain(HAIRS[dye]), 0.7, 0.0),
        Cloth::Wood => (Color::linear_rgb(0.3, 0.17, 0.075), 0.72, 0.0),
        Cloth::Iron => (Color::linear_rgb(0.34, 0.35, 0.36), 0.42, 0.85),
        Cloth::Tin => (Color::linear_rgb(0.46, 0.5, 0.52), 0.5, 0.2),
    };
    StandardMaterial { base_color, perceptual_roughness, metallic, reflectance: 0.35, ..default() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gait {
    pub phase: f32,
    pub stride: f32,
    pub afloat: f32,
    pub work: Option<f32>,
    pub seconds: f32,
    pub pitch: f32,
}

fn cycle_m(stride: f32) -> f32 {
    SHORT_CYCLE_M + (LONG_CYCLE_M - SHORT_CYCLE_M) * stride
}

fn swing_reach(stride: f32) -> f32 {
    (cycle_m(stride) / (4.0 * STANCE_HASTE * (THIGH_M + SHIN_M))).asin() * (stride / 0.25).min(1.0)
}

fn even_swing(phase: f32) -> f32 {
    (EVEN_STEP * phase.sin()).asin() / EVEN_STEP.asin()
}

pub(super) fn side_of(k: usize) -> f32 {
    if k == 0 { -1.0 } else { 1.0 }
}

impl Gait {
    pub fn moved(&mut self, seen: &Seen, delta_s: f32, afloat: bool) {
        let ease = 1.0 - (-delta_s * 9.0).exp();
        let wanted = (seen.speed_mm_s / FULL_SPEED_MM_S).clamp(0.0, 1.0) as f32;
        self.stride += (wanted - self.stride) * ease;
        self.afloat += (f32::from(u8::from(afloat)) - self.afloat) * ease;
        self.phase = (self.phase + (seen.speed_mm_s / 1000.0) as f32 * delta_s / cycle_m(self.stride) * TAU).rem_euclid(TAU);
        self.seconds = (self.seconds + delta_s).rem_euclid(3600.0);
        self.pitch = seen.pitch as f32;
    }
}

fn heave(share: f32) -> f32 {
    let lift = (share / 0.35).clamp(0.0, 1.0);
    let fall = ((share - 0.35) / 0.25).clamp(0.0, 1.0);
    let back = ((share - 0.6) / 0.4).clamp(0.0, 1.0);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    1.25 * smooth(lift) - 2.05 * smooth(fall) + 0.8 * smooth(back)
}

pub fn pose(joint: Joint, gait: &Gait, tool: Tool) -> Option<Transform> {
    let (stride, float) = (gait.stride, gait.afloat);
    let effort = gait.work.map_or(0.0, |share| (share * PI).sin());
    let lean = 0.07 * stride + 0.3 * effort + 0.35 * float * stride;
    let bends = |k: usize| {
        let phase = gait.phase + PI * k as f32;
        let kick = gait.seconds * 5.2 + PI * k as f32;
        let walk = (swing_reach(stride) * even_swing(phase) + if k == 0 { 0.32 * effort } else { -0.1 * effort }, stride * 1.15 * phase.cos().max(0.0) + 0.42 * effort + 0.03);
        let swim = (0.35 * kick.sin() + 0.15, 0.55 + 0.35 * kick.cos());
        let mix = |a: f32, b: f32| a + (b - a) * float;
        (mix(walk.0, swim.0), mix(walk.1, swim.1))
    };
    let foot_turn = |(swing, bend): (f32, f32)| (swing - bend) * 0.45 - 0.5 * float;
    let drop = |bends: (f32, f32)| {
        let (swing, turn) = (bends.0, foot_turn(bends));
        THIGH_M * swing.cos() + SHIN_M * (swing - bends.1).cos() + ANKLE_M * turn.cos() + (-TOE_M * turn.sin()).max(HEEL_M * turn.sin())
    };
    let standing = [0, 1].map(bends).into_iter().map(drop).fold(0.0, f32::max);
    let hips = standing + (FLOATING_HIP_M - standing) * float;
    let pelvis = Transform::from_translation(Vec3::Y * (hips + PELVIS_RISE_M)).with_rotation(Quat::from_rotation_x(-lean));
    let leg = |k: usize| {
        let (swing, bend) = bends(k);
        let hip = Vec3::new(HIP_SIDE_M * side_of(k), hips, 0.0);
        let thigh = Transform::from_translation(hip).with_rotation(Quat::from_rotation_x(swing));
        let shin = Transform::from_translation(thigh * (Vec3::NEG_Y * THIGH_M)).with_rotation(Quat::from_rotation_x(swing - bend));
        let foot = Transform::from_translation(shin * (Vec3::NEG_Y * SHIN_M)).with_rotation(Quat::from_rotation_x(foot_turn((swing, bend))));
        [thigh, shin, foot]
    };
    let arm = |k: usize| {
        let phase = gait.phase + PI * k as f32;
        let right = k == 1;
        let busy = gait.work.map_or(0.0, heave);
        let carry = if right { 0.42 } else { 0.0 };
        let share = if right { 0.35 } else { 1.0 };
        let walk = -stride * 0.6 * phase.sin() * share + carry + if right { 0.9 * effort + busy } else { 0.8 * effort + busy * 0.7 };
        let scull = 0.75 + 0.25 * (gait.seconds * 3.1).sin();
        let swing = walk + (scull - walk) * float * if gait.work.is_some() { 0.0 } else { 1.0 };
        let splay = side_of(k) * (0.1 + 0.55 * float) - if right { 0.0 } else { side_of(k) * 0.35 * effort };
        let bend = 0.24 + 0.2 * stride + carry * 0.9 + 0.5 * effort;
        let turn = pelvis.rotation * Quat::from_rotation_z(splay) * Quat::from_rotation_x(swing);
        let shoulder = pelvis * Vec3::new(SHOULDER_M.x * side_of(k), SHOULDER_M.y, SHOULDER_M.z);
        let upper = Transform::from_translation(shoulder).with_rotation(turn);
        let fore = Transform::from_translation(upper * (Vec3::NEG_Y * UPPER_ARM_M)).with_rotation(turn * Quat::from_rotation_z(-splay * 0.6) * Quat::from_rotation_x(bend));
        [upper, fore]
    };
    Some(match joint {
        Joint::Trunk => pelvis,
        Joint::Head => Transform::from_translation(pelvis * NECK_M).with_rotation(Quat::from_rotation_x(-lean * 0.3 + gait.pitch.clamp(-0.7, 0.7) * 0.6)),
        Joint::Thigh(k) => leg(k)[0],
        Joint::Shin(k) => leg(k)[1],
        Joint::Foot(k) => leg(k)[2],
        Joint::UpperArm(k) => arm(k)[0],
        Joint::Forearm(k) => arm(k)[1],
        Joint::Held(held) if held == tool => {
            let fore = arm(1)[1];
            let grip = fore * (Vec3::NEG_Y * (FOREARM_M + 0.075));
            Transform::from_translation(grip).with_rotation(grip_turn(tool, fore.rotation))
        }
        Joint::Held(_) => return None,
    })
}

fn grip_turn(tool: Tool, arm: Quat) -> Quat {
    match tool {
        Tool::Dig => arm * Quat::from_rotation_x(-0.55),
        Tool::Chop => arm * Quat::from_rotation_x(-FRAC_PI_2 - 0.25),
        Tool::Light => arm * Quat::from_rotation_x(-FRAC_PI_2 + 0.3),
        Tool::Douse => Quat::IDENTITY,
    }
}

pub fn in_hand(tool: Tool, work: Option<f32>, stride: f32, phase: f32) -> Transform {
    let busy = work.map_or(0.0, heave);
    let sway = Vec3::new(0.008 * phase.sin(), 0.01 * phase.cos().abs(), 0.0) * stride;
    let (rest, turn) = match tool {
        Tool::Dig => (Vec3::new(0.49, -0.628, -0.508), Quat::from_euler(EulerRot::YXZ, 0.17, 1.91, 0.0)),
        Tool::Chop => (Vec3::new(0.3, -0.33, -0.56), Quat::from_euler(EulerRot::YXZ, 0.2, -0.25, 0.12)),
        Tool::Light => (Vec3::new(0.31, -0.42, -0.62), Quat::from_euler(EulerRot::YXZ, 0.0, -0.18, -0.1)),
        Tool::Douse => (Vec3::new(0.42, -0.15, -1.0), Quat::from_rotation_x(0.3) * Quat::from_rotation_y(1.1)),
    };
    let (push, swing) = match tool {
        Tool::Dig => (Vec3::new(-0.12, -0.02, -0.22) * -busy, 0.3 * busy),
        Tool::Chop => (Vec3::new(-0.1, 0.06, 0.02) * busy, 0.95 * busy),
        Tool::Light => (Vec3::new(-0.08, 0.05, -0.25) * -busy, 0.4 * busy),
        Tool::Douse => (Vec3::new(-0.05, 0.05, 0.1) * busy, 0.9 * busy),
    };
    Transform::from_translation(rest + sway + push).with_rotation(Quat::from_rotation_x(swing) * turn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn vectors(mesh: &Mesh, attribute: bevy::mesh::MeshVertexAttribute) -> Vec<Vec3> {
        let Some(VertexAttributeValues::Float32x3(values)) = mesh.attribute(attribute) else { panic!("three floats") };
        values.iter().copied().map(Vec3::from_array).collect()
    }

    #[test]
    fn every_limb_faces_outward_and_its_normals_agree_with_its_triangles() {
        for limb in &LIMBS {
            let mesh = limb_mesh(limb);
            let (points, normals) = (vectors(&mesh, Mesh::ATTRIBUTE_POSITION), vectors(&mesh, Mesh::ATTRIBUTE_NORMAL));
            let Some(Indices::U32(indices)) = mesh.indices() else { panic!("wide indices") };
            let mut volume = 0.0;
            for corners in indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| points[corners[k] as usize]);
                volume += a.dot(b.cross(c)) / 6.0;
                let face = (b - a).cross(c - a);
                if face.length() > 1e-6 {
                    let shade = [0, 1, 2].map(|k| normals[corners[k] as usize]).into_iter().sum::<Vec3>();
                    assert!(face.dot(shade) > 0.0, "{:?} {:?}", limb.joint, limb.cloth);
                }
            }
            assert!(volume > 0.0, "{:?} {:?} is inside out", limb.joint, limb.cloth);
            assert!(normals.iter().all(|normal| (normal.length() - 1.0).abs() < 1e-3));
        }
    }

    fn walking(phase: f32) -> Gait {
        Gait { phase, stride: 1.0, ..Gait::default() }
    }

    #[test]
    fn a_planted_foot_goes_back_as_fast_as_the_walker_goes_ahead() {
        for stride in [0.4, 0.7, 1.0] {
            let ankle = |phase: f32| pose(Joint::Foot(0), &Gait { phase, stride, ..Gait::default() }, Tool::Dig).unwrap().translation.z;
            let back = ankle(PI * 1.25) - ankle(PI * 0.75);
            let ahead = cycle_m(stride) * 0.25;
            assert!((back / ahead - 1.0).abs() < 0.08, "the foot goes back {back} m while the walker goes {ahead} m");
        }
    }

    #[test]
    fn limbs_stay_joined_and_the_forward_leg_is_ahead() {
        for step in 0..24 {
            let gait = Gait { work: Some(step as f32 / 24.0), ..walking(TAU * step as f32 / 24.0) };
            let at = |joint| pose(joint, &gait, Tool::Chop).unwrap();
            for k in 0..2 {
                assert!((at(Joint::Thigh(k)).translation.distance(at(Joint::Shin(k)).translation) - THIGH_M).abs() < 1e-4);
                assert!((at(Joint::UpperArm(k)).translation.distance(at(Joint::Forearm(k)).translation) - UPPER_ARM_M).abs() < 1e-4);
            }
        }
        let ahead = pose(Joint::Shin(0), &walking(FRAC_PI_2), Tool::Dig).unwrap();
        assert!(ahead.translation.z < -0.15, "forward is -z: {ahead:?}");
    }

    #[test]
    fn only_the_tool_in_use_is_held() {
        let held = [Tool::Dig, Tool::Chop, Tool::Light, Tool::Douse].into_iter().filter(|tool| pose(Joint::Held(*tool), &Gait::default(), Tool::Light).is_some()).count();
        assert_eq!(held, 1);
    }

    #[test]
    fn a_swing_starts_and_ends_at_rest() {
        assert!(heave(0.0).abs() < 1e-6 && heave(1.0).abs() < 1e-6);
        assert!(heave(0.35) > 1.0 && heave(0.6) < -0.7);
    }

    const WIDE: f32 = 1.6;

    fn on_screen(tool: Tool, cloths: &[Cloth], work: Option<f32>) -> Vec<Vec2> {
        let held = in_hand(tool, work, 0.0, 0.0);
        let high = (crate::planet_living::FOV_RAD / 2.0).tan();
        let mut seen = Vec::new();
        for limb in LIMBS.iter().filter(|limb| limb.joint == Joint::Held(tool) && cloths.contains(&limb.cloth)) {
            let mesh = limb_mesh(limb);
            let points = vectors(&mesh, Mesh::ATTRIBUTE_POSITION);
            let Some(Indices::U32(indices)) = mesh.indices() else { panic!("wide indices") };
            for corners in indices.chunks_exact(3) {
                let (from, to) = (points[corners[0] as usize], points[corners[1] as usize]);
                for step in 0..=16 {
                    let p = held * from.lerp(to, step as f32 / 16.0);
                    if p.z < -0.1 {
                        seen.push(Vec2::new(p.x / WIDE, p.y) / (-p.z * high));
                    }
                }
            }
        }
        seen
    }

    fn inside(at: &Vec2) -> bool {
        at.abs().max_element() < 1.0
    }

    fn corners(seen: &[Vec2]) -> (Vec2, Vec2) {
        seen.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(low, high), at| (low.min(*at), high.max(*at)))
    }

    #[test]
    fn the_shovel_and_the_bucket_rest_small_and_whole_in_the_lower_right() {
        for (tool, part) in [(Tool::Dig, Cloth::Iron), (Tool::Douse, Cloth::Tin)] {
            let every: Vec<Vec2> = on_screen(tool, &[Cloth::Wood, Cloth::Iron, Cloth::Tin], None).into_iter().filter(inside).collect();
            let (low, high) = corners(&every);
            assert!(low.x > 0.1 && high.x < 0.75 && high.y < -0.1, "{tool:?} covers {low} to {high}");
            let whole = on_screen(tool, &[part], None);
            assert!(!whole.is_empty() && whole.iter().all(inside), "{tool:?} is cut off");
            let (low, high) = corners(&whole);
            assert!((0.15..0.6).contains(&(high.y - low.y)) && high.x - low.x < 0.35, "{tool:?} spans {low} to {high}");
        }
    }

    #[test]
    fn the_torch_ends_in_view_where_its_flame_stands() {
        let shaft = LIMBS.iter().filter(|limb| limb.joint == Joint::Held(Tool::Light)).collect::<Vec<_>>();
        assert_eq!(shaft.len(), 1, "a flame made of a mesh");
        let head = shaft[0].rings.iter().map(|ring| ring.along).fold(0.0, f32::max);
        assert!((0.0..0.03).contains(&(head - TORCH_TIP_M)), "the flame starts {} m below the head", head - TORCH_TIP_M);
        for work in [None, Some(0.6)] {
            let tip = in_hand(Tool::Light, work, 0.0, 0.0) * (Vec3::Y * TORCH_TIP_M);
            assert!(tip.z < -0.3 && tip.x.abs() < -tip.z, "{work:?}: {tip}");
        }
    }

    #[test]
    fn digging_drives_the_blade_down_and_away_and_never_across_the_aim() {
        let blade = |work: Option<f32>| {
            let held = in_hand(Tool::Dig, work, 0.0, 0.0);
            held * (Vec3::Y * -0.8)
        };
        let (rest, raised, driven) = (blade(None), blade(Some(0.35)), blade(Some(0.6)));
        assert!(raised.y > rest.y + 0.15 && driven.y < rest.y - 0.12 && driven.z < rest.z - 0.12, "{rest} {raised} {driven}");
        for step in 0..20 {
            let seen = on_screen(Tool::Dig, &[Cloth::Wood, Cloth::Iron], Some(step as f32 / 20.0));
            assert!(seen.iter().filter(|at| inside(at)).all(|at| at.x > 0.05), "the shovel crosses the aim at {step}");
            assert!(on_screen(Tool::Dig, &[Cloth::Iron], Some(step as f32 / 20.0)).iter().any(inside));
        }
    }

    #[test]
    fn the_bucket_is_open_under_a_thin_bow() {
        let part = |cloth: Cloth| LIMBS.iter().find(|limb| limb.joint == Joint::Held(Tool::Douse) && limb.cloth == cloth).map(limb_mesh).unwrap();
        let pail = part(Cloth::Tin);
        let (points, normals) = (vectors(&pail, Mesh::ATTRIBUTE_POSITION), vectors(&pail, Mesh::ATTRIBUTE_NORMAL));
        assert!(points.iter().all(|point| point.y <= PAIL_RIM_M + 1e-4), "something closes the bucket");
        assert!(points.iter().zip(&normals).any(|(point, normal)| point.y < -0.35 && normal.y > 0.9), "the bucket has no floor to look at");
        let bow = vectors(&part(Cloth::Iron), Mesh::ATTRIBUTE_POSITION);
        assert!(bow.iter().all(|point| (Vec2::new(point.y - PAIL_RIM_M, point.z).length() - PAIL_BOW_M).abs() < 0.01 || point.y < PAIL_RIM_M), "the bow is a sheet");
        assert!(bow.iter().any(|point| point.y > -0.02), "the bow does not reach the hand");
    }
}
