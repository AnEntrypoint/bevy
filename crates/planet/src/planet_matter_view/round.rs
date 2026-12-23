use super::cut::{CutPiece, Geometry, Key, Look, PART_VERTICES_MAX, Pace, key, parted, spanned};
use bevy::math::Vec3;
use std::collections::HashMap;
use std::sync::Arc;

const ROUNDS: usize = 2;
const TURN_LEAST_COS: f32 = 0.966;
const TURN_MOST_COS: f32 = 0.4;
const SAME_NORMAL_COS: f32 = 0.999;
const SHORTEST_SHARE: f32 = 0.004;
const BULGE_MOST: f32 = 0.15;
const TRIANGLES_MOST: usize = 40_000;

struct Edge {
    normals: [Vec3; 2],
    is_smooth: bool,
}

#[derive(Clone, Copy)]
struct Limits {
    shortest: f32,
    bulge: f32,
}

fn bent(ends: [Vec3; 2], normals: [Vec3; 2], limits: Limits) -> Option<Vec3> {
    let along = ends[1] - ends[0];
    let turn = normals[0].dot(normals[1]);
    if along.length() < limits.shortest || !(TURN_MOST_COS..TURN_LEAST_COS).contains(&turn) {
        return None;
    }
    let bulge = (normals[1] * along.dot(normals[1]) - normals[0] * along.dot(normals[0])) / 8.0;
    Some((ends[0] + ends[1]) * 0.5 + bulge.clamp_length_max((along.length() * BULGE_MOST).min(limits.bulge)))
}

fn named(geometry: &Geometry, from: u32, to: u32) -> ([Key; 2], [u32; 2]) {
    let name = |index: u32| key(Vec3::from_array(geometry.positions[index as usize]));
    let (a, b) = (name(from), name(to));
    if a <= b { ([a, b], [from, to]) } else { ([b, a], [to, from]) }
}

async fn middles(geometry: &Geometry, look: Look, limits: Limits, pace: &mut Pace) -> HashMap<[Key; 2], Vec3> {
    let mut edges: HashMap<[Key; 2], Edge> = HashMap::new();
    for triangle in geometry.indices.chunks_exact(3).filter(|triangle| !look.is_leaf(geometry.uvs[triangle[0] as usize])) {
        pace.spend(1).await;
        for at in 0..3 {
            let (name, ends) = named(geometry, triangle[at], triangle[(at + 1) % 3]);
            let normals = ends.map(|index| Vec3::from_array(geometry.normals[index as usize]));
            let edge = edges.entry(name).or_insert(Edge { normals, is_smooth: name[0] != name[1] });
            edge.is_smooth &= (0..2).all(|end| edge.normals[end].dot(normals[end]) > SAME_NORMAL_COS);
        }
    }
    pace.spend(edges.len() / 8).await;
    let smooth = edges.into_iter().filter(|(_, edge)| edge.is_smooth);
    smooth.filter_map(|(name, edge)| bent(name.map(|end| Vec3::from_array(end.map(f32::from_bits))), edge.normals, limits).map(|middle| (name, middle))).collect()
}

async fn split(from: Geometry, look: Look, middles: &HashMap<[Key; 2], Vec3>, pace: &mut Pace) -> Geometry {
    let mut out = Geometry { indices: Vec::with_capacity(from.indices.len() * 3), ..from };
    let indices = from.indices;
    let mut made: HashMap<[u32; 2], u32> = HashMap::new();
    for triangle in indices.chunks_exact(3) {
        pace.spend(1).await;
        let corners = [triangle[0], triangle[1], triangle[2]];
        if look.is_leaf(out.uvs[corners[0] as usize]) {
            out.indices.extend(corners);
            continue;
        }
        let cuts = [0, 1, 2].map(|at| {
            let (name, ends) = named(&out, corners[at], corners[(at + 1) % 3]);
            let middle = middles.get(&name)?;
            Some(*made.entry(ends).or_insert_with(|| {
                let [a, b] = ends.map(|index| index as usize);
                let normal = (Vec3::from_array(out.normals[a]) + Vec3::from_array(out.normals[b])).normalize_or(Vec3::from_array(out.normals[a]));
                out.normals.push(normal.to_array());
                out.uvs.push([0, 1].map(|axis| (out.uvs[a][axis] + out.uvs[b][axis]) * 0.5));
                out.positions.push(middle.to_array());
                out.positions.len() as u32 - 1
            }))
        });
        let turned = |first: usize| ([0, 1, 2].map(|k| corners[(first + k) % 3]), [0, 1, 2].map(|k| cuts[(first + k) % 3]));
        let first = match cuts {
            [None, Some(_), Some(_)] | [None, Some(_), None] => 1,
            [Some(_), None, Some(_)] | [None, None, Some(_)] => 2,
            _ => 0,
        };
        let ([a, b, c], cuts) = turned(first);
        match cuts {
            [Some(m), Some(n), Some(o)] => out.indices.extend([a, m, o, m, b, n, o, n, c, m, n, o]),
            [Some(m), Some(n), None] => out.indices.extend([m, b, n, a, m, n, a, n, c]),
            [Some(m), None, None] => out.indices.extend([a, m, c, m, b, c]),
            _ => out.indices.extend([a, b, c]),
        }
    }
    out
}

pub(crate) async fn rounded(source: &Geometry, look: Look) -> Geometry {
    rounded_within(source, look, [f32::INFINITY; ROUNDS]).await
}

pub(crate) async fn rounded_within(source: &Geometry, look: Look, bulges: [f32; ROUNDS]) -> Geometry {
    let mut pace = Pace::default();
    let mut made = source.clone();
    let shortest = spanned(source).1 * 2.0 * SHORTEST_SHARE;
    for bulge in bulges {
        let middles = middles(&made, look, Limits { shortest, bulge }, &mut pace).await;
        if middles.is_empty() || made.indices.len() / 3 + middles.len() * 2 > TRIANGLES_MOST {
            break;
        }
        made = split(made, look, &middles, &mut pace).await;
    }
    made
}

pub(super) async fn whole(source: Arc<Geometry>) -> Vec<CutPiece> {
    let parts = parted((*source).clone(), PART_VERTICES_MAX).await;
    let pieces = parts.into_iter().map(|geometry| {
        let (centre, radius) = spanned(&geometry);
        CutPiece { piece: 0, stem: None, geometry, centre, radius }
    });
    pieces.collect()
}
