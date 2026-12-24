use avian3d::parry::{
    bounding_volume::{Aabb, BoundingVolume},
    math::Pose,
    query::{self, Ray, RayCast, ShapeCastOptions},
};
use bevy::math::{DVec3, Vec3};

use super::{
    sweep::{Rod, sweep},
    yard::{COLLIDED, Kind, Yard},
};

const TURNS: usize = 5;
const FREES: usize = 4;
const TINY: f64 = 1e-6;
const FORGETS: u8 = 4;
const LEVEL: f64 = 0.02;
const ROOMY: f32 = 0.4;
const LOOKS: u8 = 8;

pub const GROUNDED: u32 = 1;
pub const CEILING: u32 = 2;
pub const WALL_LEFT: u32 = 4;
pub const WALL_RIGHT: u32 = 8;

#[derive(Clone, Copy)]
pub struct Bump {
    pub part: u32,
    pub share: f64,
    pub normal: DVec3,
    pub place: DVec3,
}

pub struct Walk {
    pub wish: DVec3,
    pub up: DVec3,
    pub right: DVec3,
    pub offset: f64,
    pub climb: f64,
    pub slide: f64,
    pub step: Option<[f64; 2]>,
    pub snap: f64,
    pub slides: bool,
    pub pushes: bool,
    pub mass: f64,
    pub ground: Option<Bump>,
    pub flags: u32,
    pub asleep: bool,
    pub clean: bool,
    pub(super) rests: bool,
    pub(super) last: DVec3,
    pub(super) end: DVec3,
    pub(super) age: u8,
    pub(super) hits: Vec<(u32, u8)>,
    bumps: Vec<(Bump, f64)>,
    near: Near,
}

struct Near {
    area: Aabb,
    found: Vec<u32>,
    loose: bool,
}

impl Default for Near {
    fn default() -> Self {
        Self { area: Aabb::new_invalid(), found: Vec::new(), loose: false }
    }
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            wish: DVec3::ZERO,
            up: DVec3::Y,
            right: DVec3::ZERO,
            offset: 0.02,
            climb: std::f64::consts::FRAC_1_SQRT_2 - 1e-3,
            slide: std::f64::consts::FRAC_1_SQRT_2 - 1e-3,
            step: Some([0.3, 0.1]),
            snap: 0.2,
            slides: true,
            pushes: true,
            mass: 70.0,
            ground: None,
            flags: 0,
            asleep: false,
            clean: false,
            rests: false,
            last: DVec3::ZERO,
            end: DVec3::ZERO,
            age: 0,
            hits: Vec::new(),
            bumps: Vec::new(),
            near: Near::default(),
        }
    }
}

impl Yard {
    fn blocks(&self, body: u32, part: u32) -> bool {
        let other = &self.parts[part as usize];
        other.live
            && !other.sensor
            && other.body != body
            && self.bodies[body as usize].parts.iter().any(|&mine| !self.parts[mine as usize].sensor && !self.passes(self.parts[mine as usize].layer, other.layer))
            && !self.tied(body, other.body)
    }

    fn gathers(&self, body: u32, area: &Aabb, near: &mut Near) {
        near.area = area.loosened(ROOMY);
        near.found.clear();
        near.loose = false;
        self.within(&near.area, |other| {
            if self.blocks(body, other) {
                near.loose |= matches!(self.bodies[self.parts[other as usize].body as usize].kind, Kind::Kinematic | Kind::Walker);
                near.found.push(other);
            }
        });
        near.found.sort_unstable();
    }

    fn mine(&self, part: u32, shift: DVec3) -> Pose {
        let of = &self.parts[part as usize];
        let body = &self.bodies[of.body as usize];
        let at = body.q * (of.at - body.com) + shift;
        Pose::from_parts(at.as_vec3(), (body.q * of.turn).as_quat())
    }

    fn around(&self, body: u32, part: u32, from: DVec3, way: DVec3, more: f64, near: &mut Near) -> Aabb {
        let of = &self.parts[part as usize];
        let mut pose = self.mine(part, DVec3::ZERO);
        pose.translation = (from + pose.translation.as_dvec3()).as_vec3();
        let here = of.shape.compute_aabb(&pose);
        let mut there = here;
        there.mins += way.as_vec3();
        there.maxs += way.as_vec3();
        let area = here.merged(&there).loosened(more as f32 + 0.02);
        if !near.area.contains(&area) {
            self.gathers(body, &area, near);
        }
        area
    }

    fn meets(&self, part: u32, other: u32, area: &Aabb) -> bool {
        let other = &self.parts[other as usize];
        other.fat.intersects(area) && !self.passes(self.parts[part as usize].layer, other.layer)
    }

    fn sweeps(&self, body: u32, near: &mut Near, from: DVec3, way: DVec3, offset: f64) -> Option<Bump> {
        let long = way.length();
        if long < TINY {
            return None;
        }
        let mut best: Option<Bump> = None;
        let options = ShapeCastOptions {
            max_time_of_impact: 1.0,
            target_distance: (offset * 0.5) as f32,
            stop_at_penetration: false,
            compute_impact_geometry_on_penetration: true,
        };
        for &part in &self.bodies[body as usize].parts {
            if self.parts[part as usize].sensor {
                continue;
            }
            let area = self.around(body, part, from, way, offset, near);
            let pose = self.mine(part, DVec3::ZERO);
            let shape = &self.parts[part as usize].shape;
            let mine = &self.bodies[body as usize];
            let rod = Rod::of(shape, mine.q * (self.parts[part as usize].at - mine.com), mine.q * self.parts[part as usize].turn);
            for &other in &near.found {
                if !self.meets(part, other, &area) {
                    continue;
                }
                if let Some(rod) = &rod {
                    let of = &self.parts[other as usize];
                    let under = &self.bodies[of.body as usize];
                    if let Some(met) = sweep(rod, way / long, long, offset * 0.5, &of.shape, under.feet() + under.q * of.at - from, under.q * of.turn) {
                        if let Some(met) = met {
                            let share = met.at / long;
                            if best.is_none_or(|b| share < b.share) {
                                best = Some(Bump { part: other, share, normal: met.normal, place: from + met.place });
                            }
                        }
                        continue;
                    }
                }
                let there = self.near(other, from);
                let of = &self.parts[other as usize].shape;
                let Ok(Some(hit)) = query::cast_shapes(&there, Vec3::ZERO, &*of.0, &pose, way.as_vec3(), &*shape.0, options) else {
                    continue;
                };
                let normal = (there.rotation * hit.normal1).as_dvec3().normalize_or_zero();
                if normal.dot(way) >= -1e-5 * long {
                    continue;
                }
                let share = f64::from(hit.time_of_impact);
                if best.is_none_or(|b| share < b.share) {
                    let place = from + (there * hit.witness1).as_dvec3();
                    best = Some(Bump { part: other, share, normal, place });
                }
            }
        }
        best.map(|mut bump| {
            let spare = offset * 0.5 / -(bump.normal.dot(way) / long);
            bump.share = ((bump.share * long - spare) / long).max(0.0);
            bump
        })
    }

    fn frees(&self, body: u32, walk: &mut Walk, mut x: DVec3) -> DVec3 {
        let offset = walk.offset;
        walk.age = (walk.age + 1) % LOOKS;
        for &part in &self.bodies[body as usize].parts {
            if !self.parts[part as usize].sensor {
                self.around(body, part, x, DVec3::ZERO, offset, &mut walk.near);
            }
        }
        if walk.clean && walk.age != 0 && !walk.near.loose && x == walk.end {
            return x;
        }
        walk.clean = false;
        for _ in 0..FREES {
            let mut most = 0.0;
            let mut push = DVec3::ZERO;
            for &part in &self.bodies[body as usize].parts {
                if self.parts[part as usize].sensor {
                    continue;
                }
                let area = self.around(body, part, x, DVec3::ZERO, offset, &mut walk.near);
                let pose = self.mine(part, DVec3::ZERO);
                let shape = &self.parts[part as usize].shape;
                for &other in &walk.near.found {
                    if !self.meets(part, other, &area) {
                        continue;
                    }
                    let of = &self.parts[other as usize];
                    if self.bodies[of.body as usize].dynamic() {
                        continue;
                    }
                    let there = self.near(other, x);
                    let Ok(Some(hit)) = query::contact(&there, &*of.shape.0, &pose, &*shape.0, (offset * 0.5) as f32) else {
                        continue;
                    };
                    let short = offset * 0.4 - f64::from(hit.dist);
                    if short > most && hit.normal1.is_finite() {
                        most = short;
                        push = hit.normal1.as_dvec3() * (short + offset * 0.3);
                    }
                }
            }
            if most <= 0.0 {
                walk.clean = true;
                break;
            }
            x += push;
        }
        x
    }

    fn foothold(&self, x: DVec3, walk: &Walk, bump: Bump) -> Option<Bump> {
        let rises = bump.normal.dot(walk.up);
        if rises >= walk.climb {
            return Some(bump);
        }
        if rises < 0.05 {
            return None;
        }
        let out = bump.place - x;
        let out = (out - walk.up * out.dot(walk.up)).normalize_or_zero();
        let from = bump.place + out * 0.02 + walk.up * 0.1;
        let ray = Ray::new(Vec3::ZERO, -walk.up.as_vec3());
        let hit = self.parts[bump.part as usize].shape.cast_ray_and_get_normal(&self.near(bump.part, from), &ray, 0.14, false)?;
        let normal = hit.normal.as_dvec3().normalize_or_zero();
        (hit.time_of_impact > 0.06 && normal.dot(walk.up) >= walk.climb).then_some(Bump { normal, ..bump })
    }

    pub(super) fn walks(&mut self, dt: f64) {
        for k in 0..self.on_foot.len() {
            let body = self.on_foot[k];
            if let Some(mut walk) = self.walkers[body as usize].take() {
                self.walk_one(body, &mut walk, dt);
                if walk.asleep {
                    self.dozed.push(body);
                }
                self.walkers[body as usize] = Some(walk);
            }
        }
        let walkers = &self.walkers;
        self.on_foot.retain(|&body| walkers[body as usize].as_ref().is_some_and(|walk| !walk.asleep));
    }

    pub fn rouse(&mut self, body: u32) {
        if let Some(walk) = &mut self.walkers[body as usize] {
            walk.clean = false;
            walk.rests = false;
            if walk.asleep {
                walk.asleep = false;
                if let Err(at) = self.on_foot.binary_search(&body) {
                    self.on_foot.insert(at, body);
                }
            }
        }
    }

    pub(super) fn rouses_near(&mut self, part: u32) {
        if self.stands == 0 || !self.holds(part) {
            return;
        }
        let area = self.parts[part as usize].fat;
        let mut near = Vec::new();
        self.within(&area, |other| near.push(self.parts[other as usize].body));
        for body in near {
            self.rouse(body);
        }
    }

    pub(super) fn holds(&self, part: u32) -> bool {
        let part = &self.parts[part as usize];
        !part.sensor && matches!(self.bodies[part.body as usize].kind, Kind::Static | Kind::Kinematic)
    }

    fn rested(&self, body: u32, walk: &Walk) -> bool {
        walk.rests
            && walk.wish == walk.last
            && walk.ground.is_some_and(|g| {
                let part = &self.parts[g.part as usize];
                part.live && self.bodies[part.body as usize].kind == Kind::Static
            })
            && !self.carried_near(body)
    }

    fn walk_one(&mut self, body: u32, walk: &mut Walk, dt: f64) {
        for hit in &mut walk.hits {
            hit.1 += 1;
        }
        walk.hits.retain(|h| h.1 < FORGETS);
        if self.rested(body, walk) {
            for hit in &mut walk.hits {
                hit.1 = 0;
            }
            self.bodies[body as usize].v = DVec3::ZERO;
            walk.asleep = true;
            return;
        }
        walk.near.area = Aabb::new_invalid();
        walk.last = walk.wish;
        walk.bumps.clear();
        let from = self.bodies[body as usize].x;
        let up = walk.up;
        let was = walk.ground;
        let mut ride = DVec3::ZERO;
        if let Some(ground) = was {
            let part = &self.parts[ground.part as usize];
            if part.live {
                let under = &self.bodies[part.body as usize];
                if under.kind != Kind::Static {
                    let speed = under.speed_at(ground.place);
                    ride = if under.kind == Kind::Kinematic { speed } else { speed - up * speed.dot(up).max(0.0) };
                }
                ride += under.q * under.belt;
            }
        }
        let mut x = self.frees(body, walk, from);
        let mut flags = 0;
        if ride != DVec3::ZERO {
            let way = ride * dt;
            x += self.sweeps(body, &mut walk.near, x, way, walk.offset).map_or(way, |bump| way * bump.share);
        }
        let want = walk.wish * dt;
        let rise = want.dot(up);
        let flat = want - up * rise;
        let on_foot = was.is_some() && rise <= TINY;
        let mut stands = None;
        if on_foot {
            let n = was.map_or(up, |g| g.normal);
            let along = flat - up * (flat.dot(n) / n.dot(up).max(0.1));
            x = self.slides(body, walk, x, along, true, &mut flags);
            let snap = walk.snap.max(-rise).max(walk.offset);
            let bump = self.sweeps(body, &mut walk.near, x, -up * snap, walk.offset);
            stands = bump.and_then(|bump| self.foothold(x, walk, bump));
            match stands {
                Some(bump) => x -= up * (snap * bump.share),
                None => x = self.slides(body, walk, x, up * rise.min(0.0), false, &mut flags),
            }
        } else {
            x = self.slides(body, walk, x, want, false, &mut flags);
        }
        walk.ground = None;
        if rise <= TINY {
            let feels = walk.offset + LEVEL;
            if stands.is_none() {
                stands = self.sweeps(body, &mut walk.near, x, -up * feels, walk.offset).and_then(|bump| self.foothold(x, walk, bump));
            }
            if let Some(bump) = stands {
                walk.ground = Some(bump);
                walk.bumps.push((bump, 0.0));
                flags |= GROUNDED;
            }
        }
        walk.flags = flags;
        walk.end = x;
        let firm = |bump: &(Bump, f64)| matches!(self.bodies[self.parts[bump.0.part as usize].body as usize].kind, Kind::Static | Kind::Kinematic);
        walk.rests = (x - from).length_squared() < 1e-10 && ride == DVec3::ZERO && walk.bumps.iter().all(firm);
        let one = &mut self.bodies[body as usize];
        one.v = (x - from) / dt;
        one.sent = Some((x, one.q));
        let me = one.parts.iter().copied().find(|&p| !self.parts[p as usize].sensor).unwrap_or(0);
        let bumps = std::mem::take(&mut walk.bumps);
        for &(bump, lost) in &bumps {
            let other = self.parts[bump.part as usize].body;
            if self.bodies[other as usize].dynamic() && walk.pushes && lost > 0.0 {
                let there = &self.bodies[other as usize];
                let closes = lost + there.speed_at(bump.place).dot(bump.normal);
                if closes > 0.0 && there.inverse_mass > 0.0 {
                    let share = 1.0 / (there.inverse_mass + 1.0 / walk.mass.max(1e-3));
                    self.push(other, -bump.normal * (closes * share), Some(bump.place), DVec3::ZERO);
                }
            }
            if let Some(hit) = walk.hits.iter_mut().find(|h| h.0 == bump.part) {
                hit.1 = 0;
                continue;
            }
            walk.hits.push((bump.part, 0));
            let (p, n) = (bump.place, bump.normal);
            self.events.push([COLLIDED, me.into(), bump.part.into(), p.x, p.y, p.z, n.x, n.y, n.z, lost * walk.mass]);
        }
        walk.bumps = bumps;
    }

    fn slides(&self, body: u32, walk: &mut Walk, mut x: DVec3, way: DVec3, steps: bool, flags: &mut u32) -> DVec3 {
        let up = walk.up;
        let mut left = way;
        let mut planes = [DVec3::ZERO; TURNS];
        let right = if walk.right == DVec3::ZERO { self.bodies[body as usize].q * DVec3::X } else { walk.right };
        for turn in 0..TURNS {
            if left.length() < TINY {
                break;
            }
            let Some(bump) = self.sweeps(body, &mut walk.near, x, left, walk.offset) else {
                x += left;
                break;
            };
            x += left * bump.share;
            left *= 1.0 - bump.share;
            let rises = bump.normal.dot(up);
            let lost = -walk.wish.dot(bump.normal);
            walk.bumps.push((bump, lost.max(0.0)));
            let mut normal = bump.normal;
            if rises >= walk.climb {
                if !steps && rises >= walk.slide {
                    let flat = left - up * left.dot(up);
                    left = flat;
                }
                left -= up * (left.dot(normal) / rises);
            } else {
                if rises < -0.5 {
                    *flags |= CEILING;
                } else if normal.dot(right) > 0.5 {
                    *flags |= WALL_LEFT;
                } else if normal.dot(right) < -0.5 {
                    *flags |= WALL_RIGHT;
                }
                let loose = self.bodies[self.parts[bump.part as usize].body as usize].dynamic();
                if steps && !loose && rises > -0.1 {
                    if let Some(to) = self.steps_up(body, walk, x, left) {
                        x = to;
                        break;
                    }
                }
                if !walk.slides {
                    break;
                }
                if rises > 0.0 && (steps || left.dot(up) >= 0.0) {
                    normal = (normal - up * rises).normalize_or(normal);
                }
                left -= normal * left.dot(normal).min(0.0);
            }
            for k in 0..turn {
                if left.dot(planes[k]) < -TINY {
                    let crease = planes[k].cross(normal).normalize_or_zero();
                    left = crease * left.dot(crease);
                }
            }
            if left.dot(way) <= 0.0 {
                break;
            }
            planes[turn] = normal;
        }
        x
    }

    fn is_wide(&self, near: &[u32], place: DVec3, up: DVec3) -> bool {
        let from = place + up * 0.1;
        let ray = Ray::new(Vec3::ZERO, -up.as_vec3());
        near.iter().any(|&part| {
            let shape = &self.parts[part as usize].shape;
            shape.cast_ray(&self.near(part, from), &ray, 0.2, true).is_some()
        })
    }

    fn steps_up(&self, body: u32, walk: &mut Walk, x: DVec3, left: DVec3) -> Option<DVec3> {
        let [high, wide] = walk.step?;
        let up = walk.up;
        let flat = left - up * left.dot(up);
        let ahead = flat.normalize_or_zero();
        if ahead == DVec3::ZERO {
            return None;
        }
        let rise = self.sweeps(body, &mut walk.near, x, up * high, walk.offset).map_or(high, |bump| high * bump.share);
        let above = x + up * rise;
        let reach = flat.length().max(walk.offset * 2.0);
        if self.sweeps(body, &mut walk.near, above, ahead * reach, walk.offset).is_some_and(|bump| bump.share < 0.9) {
            return None;
        }
        let over = above + ahead * reach;
        let down = self.sweeps(body, &mut walk.near, over, -up * (rise + walk.offset), walk.offset)?;
        let gain = rise - (rise + walk.offset) * down.share;
        let one = &self.bodies[body as usize];
        let tall = (down.place - (x - one.q * one.com)).dot(up);
        if gain < 1e-3 || tall > high + 1e-3 || self.foothold(over, walk, down).is_none() || !self.is_wide(&walk.near.found, down.place + ahead * wide, up) {
            return None;
        }
        Some(over - up * ((rise + walk.offset) * down.share))
    }
}
