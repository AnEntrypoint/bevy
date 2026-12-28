use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

use bevy::math::{Affine3A, Mat4, Quat, Vec3};

pub const MAX_JOINTS: usize = 256;
const LIBRARY: &[u8] = include_bytes!("humanoid_clips.bin");
const LIBRARY_RATE: f32 = 24.0;
const ARM_BLEND: f32 = 0.5;
const ARMS: [(&str, f32, f32); 8] = [
    ("LeftShoulder", ARM_BLEND, 0.0),
    ("LeftArm", ARM_BLEND, 0.0),
    ("LeftForeArm", 0.0, 0.0),
    ("LeftHand", ARM_BLEND, -FRAC_PI_2),
    ("RightShoulder", ARM_BLEND, 0.0),
    ("RightArm", ARM_BLEND, 0.0),
    ("RightForeArm", 0.0, 0.0),
    ("RightHand", ARM_BLEND, FRAC_PI_2),
];
const FEET: [[&str; 2]; 2] = [["LeftToeBase", "RightToeBase"], ["leg-left", "leg-right"]];
const TRUNKS: [&str; 3] = ["spine", "torso", "chest"];
const FLOOR_FRAMES: usize = 8;
const FALL_STRIDE: usize = 3;
const FLOOR_VERTICES: usize = 1000;
const STANCE_SHARE: f32 = 0.2;
const SPEED_BOUNDS: (f32, f32) = (0.5, 2.5);
const STRIKE_BOUNDS: (f32, f32) = (0.3, 0.7);
const STRIKE_FALLBACK: f32 = 0.5;
const SAME_BIND: f32 = 1e-3;
const LEGS: [[&str; 2]; 6] =
    [["LeftUpLeg", "LeftLeg"], ["LeftLeg", "LeftFoot"], ["LeftFoot", "LeftToeBase"], ["RightUpLeg", "RightLeg"], ["RightLeg", "RightFoot"], ["RightFoot", "RightToeBase"]];
const BIND_SLACK: f32 = 0.01;
const HIGHEST_ANKLE: f32 = 0.14;
const WIDEST_LEG: f32 = 0.14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    Idle,
    Walk,
    Run,
    Attack,
    Cast,
    Death,
}

pub const CLIPS: [Clip; 6] = [Clip::Idle, Clip::Walk, Clip::Run, Clip::Attack, Clip::Cast, Clip::Death];

fn wanted(clip: Clip) -> &'static [&'static str] {
    match clip {
        Clip::Idle => &["idle", "stand"],
        Clip::Walk => &["walk", "run"],
        Clip::Run => &["sprint", "run", "walk"],
        Clip::Attack => &["attack-melee-right", "attack"],
        Clip::Cast => &["interact-right", "cast", "spell", "attack"],
        Clip::Death => &["die", "death"],
    }
}

pub fn choose(names: &[String], clip: Clip) -> Option<usize> {
    let find = |fits: &dyn Fn(&str, &str) -> bool| wanted(clip).iter().find_map(|want| names.iter().position(|name| fits(&name.to_ascii_lowercase(), want)));
    find(&|name, want| name == want).or_else(|| find(&|name, want| name.starts_with(want)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub seconds: [f32; 6],
    pub walk: f32,
    pub run: f32,
    pub strike: f32,
}

impl Timing {
    pub const STILL: Timing = Timing { seconds: [2.5, 0.7, 0.5, 0.5, 0.5, 1.0], walk: 1.6, run: 4.8, strike: 0.5 };

    pub fn of(&self, clip: Clip) -> f32 {
        self.seconds[clip as usize]
    }
}

pub struct Bone {
    pub name: String,
    pub parent: Option<u16>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub upper: bool,
}

pub struct Skeleton {
    pub bones: Vec<Bone>,
    pub bone_of_node: Vec<u16>,
}

impl Skeleton {
    pub fn read(gltf: &gltf::Gltf, names: &[String]) -> Skeleton {
        let nodes: Vec<gltf::Node> = gltf.nodes().collect();
        let mut parents: Vec<Option<usize>> = vec![None; nodes.len()];
        for node in &nodes {
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        let mut bone_of_node = vec![0; nodes.len()];
        let mut bones: Vec<Bone> = Vec::with_capacity(nodes.len());
        let mut waiting: Vec<usize> = (0..nodes.len()).rev().filter(|&node| parents[node].is_none()).collect();
        while let Some(at) = waiting.pop() {
            let (translation, rotation, scale) = nodes[at].transform().decomposed();
            let name = names.get(at).cloned().unwrap_or_default();
            let parent = parents[at].map(|node| bone_of_node[node]);
            let lower = name.to_ascii_lowercase();
            let upper = TRUNKS.iter().any(|trunk| lower.contains(trunk)) || parent.is_some_and(|parent: u16| bones[usize::from(parent)].upper);
            bone_of_node[at] = bones.len() as u16;
            bones.push(Bone { name, parent, translation: Vec3::from(translation), rotation: Quat::from_array(rotation).normalize(), scale: Vec3::from(scale), upper });
            waiting.extend(nodes[at].children().map(|child| child.index()));
        }
        Skeleton { bones, bone_of_node }
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name == name)
    }

    fn rest(&self) -> Pose {
        Pose { turns: self.bones.iter().map(|bone| bone.rotation).collect(), shifts: self.bones.iter().map(|bone| bone.translation).collect(), lift: 0.0 }
    }

    pub fn globals(&self, pose: &Pose, out: &mut Vec<Affine3A>) {
        out.clear();
        for (at, bone) in self.bones.iter().enumerate() {
            let local = Affine3A::from_scale_rotation_translation(bone.scale, pose.turns[at], pose.shifts[at]);
            let global = match bone.parent {
                Some(parent) => out[usize::from(parent)] * local,
                None => local,
            };
            out.push(global);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Pose {
    pub turns: Vec<Quat>,
    pub shifts: Vec<Vec3>,
    pub lift: f32,
}

impl Pose {
    pub fn mix(&mut self, other: &Pose, bones: &[Bone], upper: f32, lower: f32) {
        for (at, bone) in bones.iter().enumerate() {
            let weight = if bone.upper { upper } else { lower };
            if weight <= 0.0 {
                continue;
            }
            self.turns[at] = self.turns[at].lerp(other.turns[at], weight.min(1.0));
            self.shifts[at] = self.shifts[at].lerp(other.shifts[at], weight.min(1.0));
        }
        self.lift += (other.lift - self.lift) * lower.clamp(0.0, 1.0);
    }
}

pub struct Track<T> {
    pub bone: usize,
    pub keys: Vec<T>,
}

pub struct Baked {
    pub seconds: f32,
    pub frames: usize,
    pub turns: Vec<Track<Quat>>,
    pub shifts: Vec<Track<Vec3>>,
    pub lifts: Vec<f32>,
}

impl Baked {
    fn moment(&self, seconds: f32, looping: bool) -> (usize, usize, f32) {
        let last = self.frames - 1;
        if last == 0 || self.seconds <= 0.0 {
            return (0, 0, 0.0);
        }
        let share = if looping { (seconds / self.seconds).rem_euclid(1.0) } else { (seconds / self.seconds).clamp(0.0, 1.0) };
        let at = share * last as f32;
        let lo = (at as usize).min(last);
        (lo, (lo + 1).min(last), at - lo as f32)
    }

    fn pose(&self, bones: &[Bone], seconds: f32, looping: bool, out: &mut Pose) {
        out.turns.clear();
        out.turns.extend(bones.iter().map(|bone| bone.rotation));
        out.shifts.clear();
        out.shifts.extend(bones.iter().map(|bone| bone.translation));
        let (lo, hi, share) = self.moment(seconds, looping);
        for track in &self.turns {
            out.turns[track.bone] = track.keys[lo].lerp(track.keys[hi], share);
        }
        for track in &self.shifts {
            out.shifts[track.bone] = track.keys[lo].lerp(track.keys[hi], share);
        }
        out.lift = self.lifts[lo] + (self.lifts[hi] - self.lifts[lo]) * share;
    }
}

struct SourceBone {
    name: String,
    translation: Vec3,
    rotation: Quat,
    parent_world: Quat,
}

struct SourceClip {
    frames: usize,
    turns: Vec<Quat>,
    hips: Vec<Vec3>,
}

struct Library {
    hips_height: f32,
    hips_parent_scale: f32,
    bones: Vec<SourceBone>,
    clips: Vec<SourceClip>,
}

struct Bytes<'a> {
    left: &'a [u8],
}

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.left.split_at_checked(count)?;
        self.left = rest;
        Some(head)
    }

    fn count(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }

    fn real(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn vector(&mut self) -> Option<Vec3> {
        Some(Vec3::new(self.real()?, self.real()?, self.real()?))
    }

    fn turn(&mut self) -> Option<Quat> {
        Some(Quat::from_xyzw(self.real()?, self.real()?, self.real()?, self.real()?).normalize())
    }

    fn packed(&mut self) -> Option<f32> {
        Some(f32::from(i16::from_le_bytes(self.take(2)?.try_into().ok()?)) / 32767.0)
    }

    fn packed_turn(&mut self) -> Option<Quat> {
        Some(Quat::from_xyzw(self.packed()?, self.packed()?, self.packed()?, self.packed()?).normalize())
    }
}

fn read_library(bytes: &[u8]) -> Option<Library> {
    let mut bytes = Bytes { left: bytes };
    if bytes.take(4)? != b"HUM1" {
        return None;
    }
    let (hips_height, hips_parent_scale) = (bytes.real()?, bytes.real()?);
    let mut bones = Vec::new();
    for _ in 0..bytes.count()? {
        let length = usize::from(bytes.take(1)?[0]);
        let name = std::str::from_utf8(bytes.take(length)?).ok()?.to_owned();
        bones.push(SourceBone { name, translation: bytes.vector()?, rotation: bytes.turn()?, parent_world: bytes.turn()? });
    }
    let mut clips = Vec::new();
    for _ in 0..bytes.count()? {
        let frames = bytes.count()?;
        let turns = (0..frames * bones.len()).map(|_| bytes.packed_turn()).collect::<Option<Vec<Quat>>>()?;
        let hips = (0..frames).map(|_| bytes.vector()).collect::<Option<Vec<Vec3>>>()?;
        clips.push(SourceClip { frames, turns, hips });
    }
    (bytes.left.is_empty() && clips.len() == CLIPS.len() && clips.iter().all(|clip| clip.frames > 1)).then_some(Library { hips_height, hips_parent_scale, bones, clips })
}

fn library() -> &'static Library {
    static READ: OnceLock<Library> = OnceLock::new();
    READ.get_or_init(|| read_library(LIBRARY).expect("the humanoid clips shipped with the game parse"))
}

struct Retarget {
    source: usize,
    bone: usize,
    before: Quat,
    after: Quat,
}

fn world_turn(bones: &[Bone], turns: &[Quat], bone: Option<u16>) -> Quat {
    let mut turn = Quat::IDENTITY;
    let mut above = bone.map(usize::from);
    while let Some(at) = above {
        turn = turns[at] * turn;
        above = bones[at].parent.map(usize::from);
    }
    turn
}

fn facing_ahead(parent: Quat, rest: Quat, turned: Quat) -> Quat {
    let world = parent * turned;
    let delta = world * (parent * rest).conjugate();
    let twist = Quat::from_xyzw(0.0, delta.y, 0.0, delta.w).normalize();
    (parent.conjugate() * twist.conjugate() * world).normalize()
}

pub fn retarget(skeleton: &Skeleton) -> Option<Vec<Baked>> {
    let hips = skeleton.find("Hips")?;
    FEET[0].iter().try_for_each(|foot| skeleton.find(foot).map(|_| ()))?;
    let library = library();
    let bones = &skeleton.bones;
    let rest = skeleton.rest();
    let mut globals = Vec::new();
    skeleton.globals(&rest, &mut globals);
    let links: Vec<Retarget> = library
        .bones
        .iter()
        .enumerate()
        .filter_map(|(source, from)| {
            let bone = skeleton.find(&from.name)?;
            let parent = world_turn(bones, &rest.turns, bones[bone].parent);
            let before = parent.conjugate() * from.parent_world;
            let after = from.rotation.conjugate() * from.parent_world.conjugate() * parent * bones[bone].rotation;
            Some(Retarget { source, bone, before, after })
        })
        .collect();
    let arms: Vec<(usize, f32, Quat)> = ARMS
        .iter()
        .filter_map(|(name, blend, roll)| links.iter().position(|link| library.bones[link.source].name == *name).map(|link| (link, *blend, Quat::from_rotation_y(*roll))))
        .collect();
    let hips_link = links.iter().find(|link| link.bone == hips)?;
    let hips_rest = library.bones[hips_link.source].translation;
    let parent_scale = bones[hips].parent.map_or(1.0, |parent| globals[usize::from(parent)].matrix3.x_axis.length());
    let reach = (globals[hips].translation.y / library.hips_height) * (library.hips_parent_scale / parent_scale.max(1e-9));
    let mut locals = rest.turns.clone();
    let baked = library
        .clips
        .iter()
        .zip(CLIPS)
        .map(|(clip, which)| {
            let aimed = matches!(which, Clip::Attack | Clip::Cast);
            let mut turns: Vec<Track<Quat>> = links.iter().map(|link| Track { bone: link.bone, keys: Vec::with_capacity(clip.frames) }).collect();
            for frame in 0..clip.frames {
                let row = &clip.turns[frame * library.bones.len()..][..library.bones.len()];
                locals.clone_from(&rest.turns);
                for (link, track) in links.iter().zip(&mut turns) {
                    let mut turned = (link.before * row[link.source] * link.after).normalize();
                    if aimed && link.bone == hips {
                        turned = facing_ahead(world_turn(bones, &rest.turns, bones[hips].parent), rest.turns[hips], turned);
                    }
                    locals[link.bone] = turned;
                    track.keys.push(turned);
                }
                for &(at, blend, roll) in &arms {
                    let link = &links[at];
                    let relative = locals[link.bone];
                    let parent = world_turn(bones, &locals, bones[link.bone].parent);
                    let absolute = (parent.conjugate() * library.bones[link.source].parent_world * row[link.source]).normalize();
                    locals[link.bone] = absolute;
                    turns[at].keys[frame] = (relative.slerp(absolute, blend) * roll).normalize();
                }
            }
            let shifts = clip.hips.iter().map(|at| bones[hips].translation + hips_link.before * (*at - hips_rest) * reach).collect();
            Baked { seconds: (clip.frames - 1) as f32 / LIBRARY_RATE, frames: clip.frames, turns, shifts: vec![Track { bone: hips, keys: shifts }], lifts: vec![0.0; clip.frames] }
        })
        .collect();
    Some(baked)
}

fn keyed<T: Copy>(times: &[f32], values: &[T], stepped: bool, at: f32, mix: impl Fn(T, T, f32) -> T) -> T {
    let hi = times.partition_point(|time| *time < at).min(values.len() - 1);
    let lo = hi.saturating_sub(1);
    let span = times[hi] - times[lo];
    let share = if span > 0.0 { ((at - times[lo]) / span).clamp(0.0, 1.0) } else { 1.0 };
    if stepped { values[if share >= 1.0 { hi } else { lo }] } else { mix(values[lo], values[hi], share) }
}

fn own_clip(animation: &gltf::Animation, skeleton: &Skeleton, blob: &[u8]) -> Option<Baked> {
    let data = |buffer: gltf::Buffer| (buffer.index() == 0).then_some(blob);
    let mut seconds = 0.0_f32;
    for channel in animation.channels() {
        seconds = channel.reader(data).read_inputs()?.fold(seconds, f32::max);
    }
    let frames = (seconds * LIBRARY_RATE).round() as usize + 1;
    let time = |frame: usize| if frames > 1 { seconds * frame as f32 / (frames - 1) as f32 } else { 0.0 };
    let mut baked = Baked { seconds, frames, turns: Vec::new(), shifts: Vec::new(), lifts: vec![0.0; frames] };
    for channel in animation.channels() {
        let bone = usize::from(skeleton.bone_of_node[channel.target().node().index()]);
        let reader = channel.reader(data);
        let times: Vec<f32> = reader.read_inputs()?.collect();
        let curve = channel.sampler().interpolation();
        let stepped = curve == gltf::animation::Interpolation::Step;
        let (skip, every) = if curve == gltf::animation::Interpolation::CubicSpline { (1, 3) } else { (0, 1) };
        match reader.read_outputs()? {
            gltf::animation::util::ReadOutputs::Rotations(turns) => {
                let values: Vec<Quat> = turns.into_f32().skip(skip).step_by(every).map(|q| Quat::from_array(q).normalize()).collect();
                if values.is_empty() || values.len() != times.len() {
                    return None;
                }
                baked.turns.push(Track { bone, keys: (0..frames).map(|frame| keyed(&times, &values, stepped, time(frame), Quat::slerp)).collect() });
            }
            gltf::animation::util::ReadOutputs::Translations(shifts) => {
                let values: Vec<Vec3> = shifts.skip(skip).step_by(every).map(Vec3::from).collect();
                if values.is_empty() || values.len() != times.len() {
                    return None;
                }
                baked.shifts.push(Track { bone, keys: (0..frames).map(|frame| keyed(&times, &values, stepped, time(frame), Vec3::lerp)).collect() });
            }
            _ => {}
        }
    }
    Some(baked)
}

pub fn own_clips(gltf: &gltf::Gltf, names: &[String], skeleton: &Skeleton, blob: &[u8]) -> Option<Vec<Baked>> {
    let animations: Vec<gltf::Animation> = gltf.animations().collect();
    CLIPS.iter().map(|&clip| own_clip(animations.get(choose(names, clip)?)?, skeleton, blob)).collect()
}

#[derive(Default)]
pub struct Palette {
    pub bones: Vec<u16>,
    pub inverse: Vec<Mat4>,
}

impl Palette {
    pub fn slot(&mut self, bone: u16, inverse: Mat4) -> u16 {
        let largest = inverse.to_cols_array().iter().fold(1.0_f32, |most, v| most.max(v.abs()));
        let same = |at: &usize| self.bones[*at] == bone && self.inverse[*at].abs_diff_eq(inverse, largest * SAME_BIND);
        if let Some(at) = (0..self.bones.len()).find(same) {
            return at as u16;
        }
        self.bones.push(bone);
        self.inverse.push(inverse);
        (self.bones.len() - 1) as u16
    }
}

pub fn bound(joints: [u16; 4], weights: [f32; 4], slots: &[u16]) -> ([u16; 4], [f32; 4]) {
    let total: f32 = weights.iter().sum();
    let first = slots.first().copied().unwrap_or(0);
    let known = joints.iter().zip(&weights).all(|(joint, weight)| *weight <= 0.0 || usize::from(*joint) < slots.len());
    if !known || total.is_nan() || total <= 1e-6 {
        return ([first, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
    }
    (joints.map(|joint| slots.get(usize::from(joint)).copied().unwrap_or(first)), weights.map(|weight| weight / total))
}

#[derive(Clone, Copy)]
pub struct Corner {
    pub at: Vec3,
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

fn off_segment(at: Vec3, [from, to]: [Vec3; 2]) -> f32 {
    let along = to - from;
    let share = ((at - from).dot(along) / along.length_squared().max(1e-12)).clamp(0.0, 1.0);
    at.distance(from + along * share)
}

pub fn walks_like_a_human(skeleton: &Skeleton, palette: &Palette, corners: &[Corner]) -> bool {
    let mut globals = Vec::new();
    skeleton.globals(&skeleton.rest(), &mut globals);
    let (low, high) = corners.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), corner| (low.min(corner.at.y), high.max(corner.at.y)));
    let height = high - low;
    if height.is_nan() || height <= 0.0 {
        return false;
    }
    let rests = palette.bones.iter().zip(&palette.inverse).all(|(bone, inverse)| (Mat4::from(globals[usize::from(*bone)]) * *inverse).abs_diff_eq(Mat4::IDENTITY, BIND_SLACK * height.max(1.0)));
    let place = |name: &str| skeleton.find(name).map(|bone| (bone, Vec3::from(globals[bone].translation)));
    let grounded = ["LeftFoot", "RightFoot"].iter().all(|foot| place(foot).is_some_and(|(_, at)| at.y - low <= height * HIGHEST_ANKLE));
    if !rests || !grounded {
        return false;
    }
    let legs: Vec<(usize, [Vec3; 2])> = LEGS.iter().filter_map(|[from, to]| place(from).zip(place(to)).map(|((bone, from), (_, to))| (bone, [from, to]))).collect();
    let (mut off, mut total) = (0.0, 0.0);
    for corner in corners {
        for (joint, weight) in corner.joints.iter().zip(corner.weights).filter(|(_, weight)| *weight > 0.0) {
            let bone = usize::from(palette.bones[usize::from(*joint)]);
            if let Some((_, leg)) = legs.iter().find(|(at, _)| *at == bone) {
                off += weight * off_segment(corner.at, *leg);
                total += weight;
            }
        }
    }
    total > 0.0 && off / total <= height * WIDEST_LEG
}

pub struct Rig {
    pub skeleton: Skeleton,
    pub slots: Vec<u16>,
    pub timing: Timing,
    clips: Vec<Baked>,
}

impl Rig {
    pub fn new(skeleton: Skeleton, clips: Vec<Baked>, palette: &Palette, corners: &[Corner], ground: f32) -> Rig {
        let mut rig = Rig { skeleton, slots: palette.bones.clone(), timing: Timing::STILL, clips };
        rig.land(palette, corners, ground);
        let feet = rig.contacts(ground);
        for clip in CLIPS {
            rig.timing.seconds[clip as usize] = rig.clips[clip as usize].seconds.max(1e-3);
        }
        rig.timing.walk = rig.ground_speed(Clip::Walk, &feet).unwrap_or(Timing::STILL.walk);
        rig.timing.run = rig.ground_speed(Clip::Run, &feet).unwrap_or(Timing::STILL.run).max(rig.timing.walk);
        rig.timing.strike = rig.strike_share();
        rig
    }

    pub fn pose(&self, clip: Clip, seconds: f32, out: &mut Pose) {
        let looping = matches!(clip, Clip::Idle | Clip::Walk | Clip::Run);
        self.clips[clip as usize].pose(&self.skeleton.bones, seconds, looping, out);
    }

    fn footed(&self, corner: &Corner) -> bool {
        let main = (0..4).max_by(|&a, &b| corner.weights[a].total_cmp(&corner.weights[b])).unwrap_or(0);
        let mut above = self.slots.get(usize::from(corner.joints[main])).copied();
        while let Some(at) = above {
            let bone = &self.skeleton.bones[usize::from(at)];
            if FEET.iter().flatten().any(|foot| bone.name == *foot) || bone.name == "LeftFoot" || bone.name == "RightFoot" {
                return true;
            }
            above = bone.parent;
        }
        false
    }

    fn land(&mut self, palette: &Palette, corners: &[Corner], ground: f32) {
        let thin = |all: Vec<Corner>| -> Vec<Corner> {
            let every = all.len().div_ceil(FLOOR_VERTICES).max(1);
            all.into_iter().step_by(every).collect()
        };
        let whole = thin(corners.to_vec());
        let feet = thin(corners.iter().filter(|corner| self.footed(corner)).copied().collect());
        let inverse: Vec<Affine3A> = palette.inverse.iter().map(|inverse| Affine3A::from_mat4(*inverse)).collect();
        let (mut pose, mut globals, mut matrices) = (Pose::default(), Vec::new(), Vec::new());
        for clip in CLIPS {
            let baked = &self.clips[clip as usize];
            let falling = clip == Clip::Death;
            let soles = if falling || feet.is_empty() { &whole } else { &feet };
            let last = baked.frames - 1;
            let every = if falling { FALL_STRIDE } else { last.div_ceil(FLOOR_FRAMES).max(1) };
            let frames: Vec<usize> = (0..last).step_by(every).chain([last]).collect();
            let lows: Vec<f32> = frames
                .iter()
                .map(|&frame| {
                    let seconds = baked.seconds * frame as f32 / last.max(1) as f32;
                    baked.pose(&self.skeleton.bones, seconds, false, &mut pose);
                    self.skeleton.globals(&pose, &mut globals);
                    matrices.clear();
                    matrices.extend(palette.bones.iter().zip(&inverse).map(|(bone, inverse)| globals[usize::from(*bone)] * *inverse));
                    lowest(soles, &matrices)
                })
                .collect();
            let lifts: Vec<f32> = if falling {
                let times: Vec<f32> = frames.iter().map(|&at| at as f32).collect();
                (0..baked.frames).map(|frame| ground - keyed(&times, &lows, false, frame as f32, |a, b, share| a + (b - a) * share)).collect()
            } else {
                vec![ground - lows.iter().copied().fold(f32::INFINITY, f32::min); baked.frames]
            };
            self.clips[clip as usize].lifts = lifts.into_iter().map(|lift| if lift.is_finite() { lift } else { 0.0 }).collect();
        }
    }

    fn contacts(&self, ground: f32) -> Vec<(usize, Vec3)> {
        let mut globals = Vec::new();
        self.skeleton.globals(&self.skeleton.rest(), &mut globals);
        FEET.iter()
            .flatten()
            .filter_map(|foot| self.skeleton.find(foot))
            .map(|bone| {
                let at = Vec3::from(globals[bone].translation).with_y(ground);
                (bone, globals[bone].inverse().transform_point3(at))
            })
            .collect()
    }

    fn ground_speed(&self, clip: Clip, feet: &[(usize, Vec3)]) -> Option<f32> {
        let baked = &self.clips[clip as usize];
        let steps = baked.frames - 1;
        if steps < 2 || feet.is_empty() || baked.seconds <= 0.0 {
            return None;
        }
        let trunk = self.skeleton.find("Hips").unwrap_or(0);
        let step = baked.seconds / steps as f32;
        let (mut pose, mut globals) = (Pose::default(), Vec::new());
        let mut paths: Vec<Vec<Vec3>> = vec![Vec::with_capacity(steps + 1); feet.len()];
        for frame in 0..=steps {
            baked.pose(&self.skeleton.bones, step * frame as f32, false, &mut pose);
            self.skeleton.globals(&pose, &mut globals);
            for (path, (bone, sole)) in paths.iter_mut().zip(feet) {
                path.push(globals[*bone].transform_point3(*sole) - Vec3::from(globals[trunk].translation).with_y(0.0));
            }
        }
        stance_speed(&paths, step)
    }

    fn strike_share(&self) -> f32 {
        let baked = &self.clips[Clip::Attack as usize];
        let Some(hand) = self.skeleton.find("RightHand") else { return STRIKE_FALLBACK };
        let last = baked.frames - 1;
        let (mut pose, mut globals) = (Pose::default(), Vec::new());
        let mut furthest = (f32::NEG_INFINITY, 0);
        for frame in 0..=last {
            baked.pose(&self.skeleton.bones, baked.seconds * frame as f32 / last.max(1) as f32, false, &mut pose);
            self.skeleton.globals(&pose, &mut globals);
            let reach = globals[hand].translation.z;
            if reach > furthest.0 {
                furthest = (reach, frame);
            }
        }
        (furthest.1 as f32 / last.max(1) as f32).clamp(STRIKE_BOUNDS.0, STRIKE_BOUNDS.1)
    }
}

fn lowest(corners: &[Corner], matrices: &[Affine3A]) -> f32 {
    corners
        .iter()
        .map(|corner| (0..4).filter(|&k| corner.weights[k] > 0.0).map(|k| corner.weights[k] * matrices[usize::from(corner.joints[k])].transform_point3(corner.at).y).sum::<f32>())
        .fold(f32::INFINITY, f32::min)
}

pub fn stance_speed(paths: &[Vec<Vec3>], step: f32) -> Option<f32> {
    let mut speeds = Vec::new();
    let mut reach = 0.0_f32;
    let mut seconds = 0.0_f32;
    for path in paths {
        let low = path.iter().map(|at| at.y).fold(f32::INFINITY, f32::min);
        let high = path.iter().map(|at| at.y).fold(f32::NEG_INFINITY, f32::max);
        let limit = low + (high - low) * STANCE_SHARE;
        reach = path.iter().fold(reach, |most, at| most.max(at.with_y(0.0).length()));
        seconds = step * (path.len().max(1) - 1) as f32;
        speeds.extend(path.windows(2).filter(|pair| pair[0].y <= limit && pair[1].y <= limit).map(|pair| (pair[0].z - pair[1].z) / step));
    }
    if reach <= 0.0 || seconds <= 0.0 {
        return None;
    }
    let expected = 4.0 * reach / seconds;
    speeds.sort_by(f32::total_cmp);
    let measured = speeds.get(speeds.len() / 2).copied().filter(|speed| *speed > 0.0).unwrap_or(expected);
    Some(measured.clamp(expected * SPEED_BOUNDS.0, expected * SPEED_BOUNDS.1))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn mannequin(parent_scale: f32) -> Skeleton {
        let rows: [(&str, Option<u16>, [f32; 3]); 23] = [
            ("root", None, [0.0, 0.0, 0.0]),
            ("Hips", Some(0), [0.0, 0.94, 0.0]),
            ("Spine", Some(1), [0.0, 0.1, 0.0]),
            ("Spine1", Some(2), [0.0, 0.15, 0.0]),
            ("Spine2", Some(3), [0.0, 0.15, 0.0]),
            ("Neck", Some(4), [0.0, 0.12, 0.0]),
            ("Head", Some(5), [0.0, 0.1, 0.0]),
            ("LeftShoulder", Some(4), [0.05, 0.1, 0.0]),
            ("LeftArm", Some(7), [0.12, 0.0, 0.0]),
            ("LeftForeArm", Some(8), [0.27, 0.0, 0.0]),
            ("LeftHand", Some(9), [0.25, 0.0, 0.0]),
            ("RightShoulder", Some(4), [-0.05, 0.1, 0.0]),
            ("RightArm", Some(11), [-0.12, 0.0, 0.0]),
            ("RightForeArm", Some(12), [-0.27, 0.0, 0.0]),
            ("RightHand", Some(13), [-0.25, 0.0, 0.0]),
            ("LeftUpLeg", Some(1), [0.1, -0.05, 0.0]),
            ("LeftLeg", Some(15), [0.0, -0.42, 0.0]),
            ("LeftFoot", Some(16), [0.0, -0.4, 0.0]),
            ("LeftToeBase", Some(17), [0.0, -0.06, 0.13]),
            ("RightUpLeg", Some(1), [-0.1, -0.05, 0.0]),
            ("RightLeg", Some(19), [0.0, -0.42, 0.0]),
            ("RightFoot", Some(20), [0.0, -0.4, 0.0]),
            ("RightToeBase", Some(21), [0.0, -0.06, 0.13]),
        ];
        let mut bones: Vec<Bone> = Vec::new();
        for (name, parent, at) in rows {
            let upper = name.starts_with("Spine") || parent.is_some_and(|parent| bones[usize::from(parent)].upper);
            let (scale, shrink) = if parent.is_none() { (parent_scale, 1.0) } else { (1.0, parent_scale) };
            bones.push(Bone { name: name.to_owned(), parent, translation: Vec3::from(at) / shrink, rotation: Quat::IDENTITY, scale: Vec3::splat(scale), upper });
        }
        let bone_of_node = (0..bones.len() as u16).collect();
        Skeleton { bones, bone_of_node }
    }

    fn fleshed(skeleton: &Skeleton) -> (Palette, Vec<Corner>) {
        let mut globals = Vec::new();
        skeleton.globals(&skeleton.rest(), &mut globals);
        let mut palette = Palette::default();
        let mut corners = Vec::new();
        for (bone, global) in globals.iter().enumerate() {
            let slot = palette.slot(bone as u16, Mat4::from(global.inverse()));
            corners.push(Corner { at: Vec3::from(global.translation), joints: [slot, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] });
        }
        (palette, corners)
    }

    pub fn mannequin_rig(parent_scale: f32) -> Rig {
        let skeleton = mannequin(parent_scale);
        let clips = retarget(&skeleton).expect("the mannequin is a humanoid");
        let (palette, corners) = fleshed(&skeleton);
        Rig::new(skeleton, clips, &palette, &corners, 0.0)
    }

    #[test]
    fn a_body_that_fits_its_legs_walks_like_a_human() {
        for scale in [1.0, 0.01] {
            let skeleton = mannequin(scale);
            let (palette, corners) = fleshed(&skeleton);
            assert!(walks_like_a_human(&skeleton, &palette, &corners), "scale {scale}");
        }
    }

    #[test]
    fn a_skin_bound_to_another_pose_does_not_walk() {
        let skeleton = mannequin(0.01);
        let (mut palette, corners) = fleshed(&skeleton);
        let knee = skeleton.find("LeftLeg").unwrap();
        palette.inverse[knee] = palette.inverse[knee] * Mat4::from_translation(Vec3::Y * 0.3);
        assert!(!walks_like_a_human(&skeleton, &palette, &corners));
    }

    #[test]
    fn a_long_body_hung_on_the_legs_does_not_walk() {
        let skeleton = mannequin(1.0);
        let (palette, corners) = fleshed(&skeleton);
        let thigh = skeleton.find("LeftUpLeg").unwrap() as u16;
        let tail = (1..=12).map(|step| Corner { at: Vec3::new(0.0, 0.5, -0.1 * step as f32), joints: [thigh, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] });
        let beast: Vec<Corner> = corners.into_iter().chain(tail).collect();
        assert!(!walks_like_a_human(&skeleton, &palette, &beast));
    }

    #[test]
    fn a_body_standing_below_its_feet_does_not_walk() {
        let skeleton = mannequin(1.0);
        let (palette, mut corners) = fleshed(&skeleton);
        let spine = skeleton.find("Spine").unwrap() as u16;
        corners.push(Corner { at: Vec3::new(0.0, -0.4, 0.0), joints: [spine, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] });
        assert!(!walks_like_a_human(&skeleton, &palette, &corners));
    }

    fn bone_heights(rig: &Rig, clip: Clip, seconds: f32) -> Vec<f32> {
        let (mut pose, mut globals) = (Pose::default(), Vec::new());
        rig.pose(clip, seconds, &mut pose);
        rig.skeleton.globals(&pose, &mut globals);
        globals.iter().map(|global| global.translation.y + pose.lift).collect()
    }

    fn names(all: &[&str]) -> Vec<String> {
        all.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_model_with_its_own_clips_plays_the_nearest_of_them() {
        let own = names(&["static", "idle", "walk", "sprint", "die", "attack-melee-right", "attack-melee-left", "interact-right"]);
        assert_eq!(CLIPS.map(|clip| choose(&own, clip)), [Some(1), Some(2), Some(3), Some(5), Some(7), Some(4)]);
        let few = names(&["Idle_A", "Run", "Attack1", "Death"]);
        assert_eq!(CLIPS.map(|clip| choose(&few, clip)), [Some(0), Some(1), Some(1), Some(2), Some(2), Some(3)]);
        assert_eq!(choose(&names(&["walk"]), Clip::Death), None);
    }

    #[test]
    fn the_shipped_library_holds_the_six_clips_at_their_lengths() {
        let library = library();
        assert_eq!(library.bones.len(), 22);
        let frames: Vec<usize> = library.clips.iter().map(|clip| clip.frames).collect();
        assert_eq!(frames, [61, 33, 23, 11, 13, 58]);
        assert!(read_library(&LIBRARY[..LIBRARY.len() - 1]).is_none());
    }

    #[test]
    fn a_retargeted_humanoid_stands_walks_and_ends_its_death_on_the_ground() {
        for scale in [1.0, 0.01] {
            let rig = mannequin_rig(scale);
            let head = rig.skeleton.find("Head").unwrap();
            let standing = bone_heights(&rig, Clip::Idle, 0.4);
            assert!(standing[head] > 1.2, "scale {scale}: the head stands at {}", standing[head]);
            let fallen = bone_heights(&rig, Clip::Death, 99.0);
            assert!(fallen[head] < 0.6, "scale {scale}: the head lies at {}", fallen[head]);
            let low = fallen.iter().copied().fold(f32::INFINITY, f32::min);
            assert!(low.abs() < 1e-3, "scale {scale}: the lowest bone of the fallen body is at {low}");
            assert!(rig.timing.walk > 0.3 && rig.timing.run > rig.timing.walk * 1.5, "scale {scale}: {:?}", rig.timing);
        }
    }

    fn hips_yaw_against_idle(rig: &Rig, clip: Clip, seconds: f32) -> f32 {
        let hips = rig.skeleton.find("Hips").unwrap();
        let turn = |clip: Clip, seconds: f32| {
            let (mut pose, mut globals) = (Pose::default(), Vec::new());
            rig.pose(clip, seconds, &mut pose);
            rig.skeleton.globals(&pose, &mut globals);
            globals[hips].to_scale_rotation_translation().1
        };
        let delta = turn(clip, seconds) * turn(Clip::Idle, 0.0).conjugate();
        let yaw = 2.0 * delta.y.atan2(delta.w);
        (yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
    }

    #[test]
    fn an_attack_and_a_cast_keep_the_hips_facing_the_target() {
        for scale in [1.0, 0.01] {
            let rig = mannequin_rig(scale);
            for clip in [Clip::Attack, Clip::Cast] {
                let baked = &rig.clips[clip as usize];
                for frame in 0..baked.frames {
                    let seconds = baked.seconds * frame as f32 / (baked.frames - 1) as f32;
                    let yaw = hips_yaw_against_idle(&rig, clip, seconds).to_degrees();
                    assert!(yaw.abs() <= 15.0, "scale {scale}: {clip:?} frame {frame} turns the hips {yaw} degrees");
                }
            }
        }
    }

    #[test]
    fn a_stance_foot_moving_back_at_a_speed_measures_that_speed() {
        let step = 0.05;
        let path: Vec<Vec3> = (0..=20)
            .map(|frame| {
                let phase = frame as f32 / 20.0;
                if phase <= 0.5 { Vec3::new(0.1, 0.0, 0.5 - phase * 2.0) } else { Vec3::new(0.1, ((phase - 0.5) * 2.0 * std::f32::consts::PI).sin() * 0.3, (phase - 0.5) * 2.0 - 0.5) }
            })
            .collect();
        let speed = stance_speed(&[path], step).unwrap();
        assert!((speed - 2.0).abs() < 0.05, "{speed}");
        assert_eq!(stance_speed(&[vec![Vec3::ZERO; 4]], step), None);
    }

    #[test]
    fn the_palette_shares_equal_binds_and_keeps_different_ones_apart() {
        let mut palette = Palette::default();
        let a = palette.slot(3, Mat4::IDENTITY);
        assert_eq!(palette.slot(3, Mat4::from_translation(Vec3::splat(1e-5))), a);
        assert_ne!(palette.slot(3, Mat4::from_translation(Vec3::X)), a);
        assert_ne!(palette.slot(4, Mat4::IDENTITY), a);
    }

    #[test]
    fn a_vertex_is_bound_by_normalised_weights_and_never_to_nothing() {
        assert_eq!(bound([0, 1, 0, 0], [1.0, 3.0, 0.0, 0.0], &[5, 6]), ([5, 6, 5, 5], [0.25, 0.75, 0.0, 0.0]));
        assert_eq!(bound([0, 1, 0, 0], [0.0; 4], &[5, 6]), ([5, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]));
        assert_eq!(bound([9, 1, 0, 0], [1.0, 0.0, 0.0, 0.0], &[5, 6]), ([5, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]));
    }

    #[test]
    fn mixing_moves_only_the_masked_half() {
        let rig = mannequin_rig(1.0);
        let (mut idle, mut attack) = (Pose::default(), Pose::default());
        rig.pose(Clip::Idle, 0.0, &mut idle);
        rig.pose(Clip::Attack, 0.2, &mut attack);
        let mut mixed = idle.clone();
        mixed.mix(&attack, &rig.skeleton.bones, 1.0, 0.0);
        let (arm, leg) = (rig.skeleton.find("RightArm").unwrap(), rig.skeleton.find("LeftUpLeg").unwrap());
        assert!(mixed.turns[arm].abs_diff_eq(attack.turns[arm], 1e-4) || mixed.turns[arm].abs_diff_eq(-attack.turns[arm], 1e-4));
        assert_eq!(mixed.turns[leg], idle.turns[leg]);
        assert_eq!(mixed.lift, idle.lift);
    }
}
