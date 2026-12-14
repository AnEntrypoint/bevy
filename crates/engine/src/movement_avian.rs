use avian3d::prelude::*;
use bevy::prelude::*;

pub fn metres(v: i32) -> f32 {
    v as f32 / 65_536.0
}

pub fn ground_point(x: i32, y: i32) -> Vec3 {
    Vec3::new(metres(x), 0.0, metres(y))
}

pub fn neighbours(query: &SpatialQuery, filter: &SpatialQueryFilter, x: i32, y: i32, radius: i32) -> Vec<Entity> {
    query.shape_intersections(&Collider::sphere(metres(radius)), ground_point(x, y), Quat::IDENTITY, filter)
}

pub fn footprint_blocked(
    query: &SpatialQuery,
    filter: &SpatialQueryFilter,
    x: i32,
    y: i32,
    radius: i32,
    blocks: impl Fn(Entity) -> bool,
) -> bool {
    neighbours(query, filter, x, y, radius).into_iter().any(blocks)
}

pub fn clearance_hits(query: &SpatialQuery, static_filter: &SpatialQueryFilter, x: i32, y: i32, radius: i32) -> bool {
    if radius <= 0 {
        return false;
    }
    !neighbours(query, static_filter, x, y, radius).is_empty()
}

pub fn agrees(integer_answer: bool, avian_answer: bool) -> bool {
    integer_answer == avian_answer
}
