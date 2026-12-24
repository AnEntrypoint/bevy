use avian3d::parry::{
    math::Pose,
    partitioning::TraversalAction,
    query::{self, Ray, RayCast, ShapeCastOptions},
    shape::SharedShape,
};
use bevy::math::{DQuat, DVec3, Vec3};

use super::yard::{Kind, Yard};

pub const GROUND: u32 = 31;

#[derive(Clone, Copy, Default)]
pub struct Filter {
    pub bodies: u8,
    pub sensors: bool,
    pub ground: bool,
    pub least: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub part: u32,
    pub distance: f64,
    pub normal: DVec3,
    pub place: DVec3,
    pub face: u32,
}

impl Yard {
    fn answers(&self, part: u32, filter: &Filter) -> bool {
        let of = &self.parts[part as usize];
        let kind = self.bodies[of.body as usize].kind;
        of.live
            && !self.skips(part)
            && (filter.sensors || !of.sensor)
            && (filter.ground || of.layer != GROUND)
            && of.size >= filter.least
            && match filter.bodies {
                1 => kind == Kind::Static,
                2 => kind != Kind::Static,
                3 => matches!(kind, Kind::Static | Kind::Kinematic),
                _ => true,
            }
    }

    pub fn ray(&self, from: DVec3, way: DVec3, most: f64, filter: &Filter, all: Option<&mut Vec<Hit>>) -> Option<Hit> {
        let world = Ray::new(from.as_vec3(), way.as_vec3());
        let own = Ray::new(Vec3::ZERO, way.as_vec3());
        let mut best: Option<Hit> = None;
        let mut hits = all;
        self.tree.traverse(|node| {
            let reach = if hits.is_some() { most } else { best.map_or(most, |b| b.distance) };
            if node.cast_ray(&world, reach as f32 + 0.05) > reach as f32 + 0.05 {
                return TraversalAction::Prune;
            }
            let Some(part) = node.leaf_data() else {
                return TraversalAction::Continue;
            };
            if !self.answers(part, filter) {
                return TraversalAction::Continue;
            }
            let pose = self.near(part, from);
            if let Some(found) = self.parts[part as usize].shape.cast_ray_and_get_normal(&pose, &own, reach as f32, true) {
                let normal = found.normal.as_dvec3().normalize_or_zero();
                let distance = f64::from(found.time_of_impact);
                let hit = Hit {
                    part,
                    distance,
                    normal: if normal == DVec3::ZERO { -way } else if normal.dot(way) > 0.0 { -normal } else { normal },
                    place: from + way * distance,
                    face: found.subshape,
                };
                if let Some(hits) = hits.as_deref_mut() {
                    hits.push(hit);
                }
                if best.is_none_or(|b| hit.distance < b.distance || hit.distance == b.distance && part < b.part) {
                    best = Some(hit);
                }
            }
            TraversalAction::Continue
        });
        if let Some(hits) = hits {
            hits.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.part.cmp(&b.part)));
        }
        best
    }

    pub fn shape_ray(&self, shape: &SharedShape, turn: DQuat, from: DVec3, way: DVec3, most: f64, filter: &Filter, mut all: Option<&mut Vec<Hit>>) -> Option<Hit> {
        let world = Pose::from_parts(from.as_vec3(), turn.as_quat());
        let here = shape.compute_aabb(&world);
        let mut area = here;
        let went = (way * most).as_vec3();
        area.mins = here.mins.min(here.mins + went) - 0.05;
        area.maxs = here.maxs.max(here.maxs + went) + 0.05;
        let mut found = Vec::new();
        self.within(&area, |part| {
            if self.answers(part, filter) {
                found.push(part);
            }
        });
        found.sort_unstable();
        let own = Pose::from_parts(Vec3::ZERO, turn.as_quat());
        let mut best: Option<Hit> = None;
        for part in found {
            let there = self.near(part, from);
            let options = ShapeCastOptions::with_max_time_of_impact(most as f32);
            let Ok(Some(hit)) = query::cast_shapes(&there, Vec3::ZERO, &*self.parts[part as usize].shape.0, &own, way.as_vec3(), &*shape.0, options) else {
                continue;
            };
            let normal = (there.rotation * hit.normal1).as_dvec3().normalize_or(-way);
            let hit = Hit {
                part,
                distance: f64::from(hit.time_of_impact),
                normal,
                place: from + (there * hit.witness1).as_dvec3(),
                face: hit.subshape1,
            };
            if let Some(all) = all.as_deref_mut() {
                all.push(hit);
            }
            if best.is_none_or(|b| hit.distance < b.distance) {
                best = Some(hit);
            }
        }
        if let Some(all) = all {
            all.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.part.cmp(&b.part)));
        }
        best
    }

    pub fn overlaps(&self, shape: &SharedShape, turn: DQuat, at: DVec3, filter: &Filter, out: &mut Vec<u32>) {
        let area = shape.compute_aabb(&Pose::from_parts(at.as_vec3(), turn.as_quat()));
        let own = Pose::from_parts(Vec3::ZERO, turn.as_quat());
        let first = out.len();
        self.within(&area, |part| {
            let hits = || query::intersection_test(&self.near(part, at), &*self.parts[part as usize].shape.0, &own, &*shape.0).is_ok_and(|hit| hit.intersecting);
            if self.answers(part, filter) && hits() {
                out.push(part);
            }
        });
        out[first..].sort_unstable();
    }

    pub fn boxed(&self, mins: DVec3, maxs: DVec3, filter: &Filter, out: &mut Vec<u32>) {
        let area = avian3d::parry::bounding_volume::Aabb::new(mins.as_vec3(), maxs.as_vec3());
        self.within(&area, |part| {
            if self.answers(part, filter) {
                out.push(part);
            }
        });
        out.sort_unstable();
    }
}
