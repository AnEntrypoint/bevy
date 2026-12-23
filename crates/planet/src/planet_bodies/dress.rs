use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use jayzee_world::bodies::{Id, Kind};
use jayzee_world::hash::mix3;
use std::f32::consts::{PI, TAU};

pub const VARIANTS: u32 = 3;
const GRAIN_SIDE: usize = 128;
const STAVES: usize = 18;
const HOOP_HALF_M: f32 = 0.021;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skin {
    Wood,
    Iron,
    Husk,
    Paint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detail {
    Near,
    Far,
}

type Colour = [f32; 3];

const STAVE: Colour = [0.40, 0.255, 0.140];
const STAVE_END: Colour = [0.50, 0.36, 0.22];
const HOOP: Colour = [0.22, 0.19, 0.17];
const RUST: Colour = [0.33, 0.155, 0.075];
const DRIFTWOOD: Colour = [0.50, 0.44, 0.355];
const BARK: Colour = [0.215, 0.165, 0.120];
const CUT: Colour = [0.66, 0.53, 0.37];
const PLANK: Colour = [0.55, 0.42, 0.265];
const NAIL: Colour = [0.13, 0.11, 0.10];
const HUSK: Colour = [0.27, 0.165, 0.085];
const HUSK_PALE: Colour = [0.46, 0.335, 0.185];
const RED: Colour = [0.62, 0.060, 0.035];
const WHITE: Colour = [0.80, 0.78, 0.72];
const WEED: Colour = [0.085, 0.125, 0.050];
const LAMP: Colour = [0.85, 0.52, 0.06];

fn mixed(a: Colour, b: Colour, share: f32) -> Colour {
    let share = share.clamp(0.0, 1.0);
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * share)
}

fn shaded(colour: Colour, by: f32) -> Colour {
    colour.map(|c| c * by)
}

fn chance(a: i32, b: i32, c: i32) -> f32 {
    (mix3(a, b, c) & 0xffff) as f32 / 65_535.0
}

fn stepped(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
struct Vertex {
    at: Vec3,
    colour: Colour,
    uv: [f32; 2],
}

#[derive(Clone, Default)]
pub struct Form {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub colours: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl Form {
    fn sheet(&mut self, inside: Vec3, across: usize, along: usize, vertex: impl Fn(usize, usize) -> Vertex) {
        let points: Vec<Vertex> = (0..=along).flat_map(|j| (0..=across).map(move |i| (i, j))).map(|(i, j)| vertex(i, j)).collect();
        let at = |i: usize, j: usize| (j * (across + 1) + i) as u32;
        let cells = (0..along).flat_map(|j| (0..across).map(move |i| (i, j)));
        let faces = cells.flat_map(|(i, j)| [[at(i, j), at(i + 1, j), at(i + 1, j + 1)], [at(i, j), at(i + 1, j + 1), at(i, j + 1)]]).collect();
        self.patch(inside, &points, faces);
    }

    fn patch(&mut self, inside: Vec3, points: &[Vertex], faces: Vec<[u32; 3]>) {
        let crossed = |[a, b, c]: [u32; 3]| {
            let [a, b, c] = [a, b, c].map(|k| points[k as usize].at);
            ((b - a).cross(c - a), (a + b + c) / 3.0)
        };
        let facing: f32 = faces.iter().map(|face| crossed(*face)).map(|(normal, middle)| normal.dot(middle - inside)).sum();
        let faces: Vec<[u32; 3]> = if facing < 0.0 { faces.into_iter().map(|[a, b, c]| [a, c, b]).collect() } else { faces };
        let mut normals = vec![Vec3::ZERO; points.len()];
        for face in &faces {
            let (normal, _) = crossed(*face);
            face.iter().for_each(|k| normals[*k as usize] += normal);
        }
        let seams: Vec<(usize, usize)> = (0..points.len()).flat_map(|a| (a + 1..points.len()).map(move |b| (a, b))).filter(|(a, b)| points.len() <= 1_200 && points[*a].at.distance_squared(points[*b].at) < 1e-10).collect();
        for (a, b) in seams {
            let joined = normals[a] + normals[b];
            (normals[a], normals[b]) = (joined, joined);
        }
        let first = self.positions.len() as u32;
        self.positions.extend(points.iter().map(|point| point.at));
        self.normals.extend(normals.into_iter().map(|normal| normal.normalize_or(Vec3::Y)));
        self.colours.extend(points.iter().map(|Vertex { colour: [r, g, b], .. }| [*r, *g, *b, 1.0]));
        self.uvs.extend(points.iter().map(|point| point.uv));
        self.indices.extend(faces.into_iter().flatten().map(|k| first + k));
    }

    fn flat(&mut self, inside: Vec3, corners: &[Vec3], colour: Colour, uv: impl Fn(Vec3) -> [f32; 2]) {
        let points: Vec<Vertex> = corners.iter().map(|at| Vertex { at: *at, colour, uv: uv(*at) }).collect();
        let faces = (2..corners.len() as u32).map(|k| [0, k - 1, k]).collect();
        self.patch(inside, &points, faces);
    }

    fn board(&mut self, middle: Vec3, half: Vec3, bevel: f32, colour: Colour, shift: f32) {
        let long = (0..3).fold(0, |best, k| if half[k] > half[best] { k } else { best });
        let uv = |at: Vec3| [at[(long + 1) % 3] * 3.0 + at[(long + 2) % 3] * 3.0 + shift, at[long] * 1.6 + shift * 0.37];
        let corner = |signs: Vec3, axis: usize| {
            let mut reach = half - Vec3::splat(bevel);
            reach[axis] = half[axis];
            middle + signs * reach
        };
        let sides = [-1.0f32, 1.0];
        for axis in 0..3 {
            let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in sides {
                let signed = |on_b: f32, on_c: f32| {
                    let mut signs = Vec3::ZERO;
                    (signs[axis], signs[b], signs[c]) = (side, on_b, on_c);
                    signs
                };
                self.flat(middle, &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(p, q)| corner(signed(p, q), axis)), colour, uv);
                if bevel <= 0.0 {
                    continue;
                }
                for other in sides {
                    let edge = [(-1.0, axis), (1.0, axis), (1.0, b), (-1.0, b)].map(|(end, on)| corner(signed(other, end), on));
                    self.flat(middle, &edge, shaded(colour, 0.86), uv);
                }
            }
        }
        for signs in (0..if bevel > 0.0 { 8 } else { 0 }).map(|n| Vec3::new(sides[n & 1], sides[n >> 1 & 1], sides[n >> 2 & 1])) {
            self.flat(middle, &[0, 1, 2].map(|axis| corner(signs, axis)), shaded(colour, 0.8), uv);
        }
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.indices))
    }
}

fn round(angle: f32, radius: f32, y: f32) -> Vec3 {
    Vec3::new(radius * angle.cos(), y, radius * angle.sin())
}

fn bulge(y: f32) -> f32 {
    0.292 - 0.052 * (y / 0.44) * (y / 0.44)
}

fn barrel(variant: i32, detail: Detail) -> Vec<(Skin, Form)> {
    let is_far = detail == Detail::Far;
    let (mut wood, mut iron) = (Form::default(), Form::default());
    let half = 0.44f32;
    let edges: &[(f32, f32, f32)] = if is_far { &[(0.0, 1.0, 0.91), (1.0, 1.0, 0.91)] } else { &[(0.0, 0.978, 0.45), (0.07, 1.0, 0.9), (0.5, 1.004, 1.0), (0.93, 1.0, 0.9), (1.0, 0.978, 0.45)] };
    let (rows, around, hoop_sides) = if is_far { (4usize, 18usize, 18usize) } else { (14, 48, 54) };
    for stave in 0..STAVES {
        let tint = 0.78 + 0.4 * chance(stave as i32, variant, 11);
        let shift = chance(stave as i32, variant, 12);
        wood.sheet(Vec3::ZERO, edges.len() - 1, rows, |i, j| {
            let (share, reach, shade) = edges[i];
            let y = half * (2.0 * j as f32 / rows as f32 - 1.0);
            let worn = mixed(STAVE, STAVE_END, stepped(0.36, 0.44, y.abs()) * 0.6);
            Vertex { at: round((stave as f32 + share) / STAVES as f32 * TAU, bulge(y) * reach, y), colour: shaded(worn, tint * shade), uv: [share * 0.22 + shift, y * 1.4 + shift * 3.0] }
        });
    }
    for side in [-1.0f32, 1.0] {
        let (rim, sunk) = (half * side, (half - 0.035) * side);
        wood.sheet(Vec3::ZERO, around, 1, |i, j| {
            let radius = if j == 0 { bulge(half) * 0.985 } else { bulge(half) - 0.024 };
            Vertex { at: round(i as f32 / around as f32 * TAU, radius, rim), colour: STAVE_END, uv: [i as f32 / around as f32 * 8.0, j as f32 * 0.05] }
        });
        if is_far {
            wood.sheet(Vec3::ZERO, around, 1, |i, j| {
                let (radius, y) = if j == 0 { (bulge(half) - 0.024, rim) } else { (0.0, sunk) };
                let at = round(i as f32 / around as f32 * TAU, radius, y);
                Vertex { at, colour: shaded(STAVE_END, 0.85), uv: [at.x * 2.0, at.z * 1.5] }
            });
            continue;
        }
        let faces_axis = wood.indices.len();
        wood.sheet(Vec3::new(0.0, rim * 0.5, 0.0), around, 1, |i, j| {
            let y = if j == 0 { rim } else { sunk };
            Vertex { at: round(i as f32 / around as f32 * TAU, bulge(half) - 0.024, y), colour: shaded(STAVE, 0.6), uv: [i as f32 / around as f32 * 8.0, y] }
        });
        wood.turn_inside_out(faces_axis);
        for plank in 0..6 {
            let reach = bulge(half) - 0.022;
            let edge = |k: usize| (k as f32 / 3.0 - 1.0) * reach;
            let (low, high) = (edge(plank) + 0.0015, edge(plank + 1) - 0.0015);
            let tint = 0.8 + 0.35 * chance(plank as i32, variant, 13 + side as i32);
            wood.sheet(Vec3::ZERO, 4, 2, |i, j| {
                let x = low + (high - low) * i as f32 / 4.0;
                let wide = (reach * reach - x * x).max(0.0).sqrt();
                let z = wide * (j as f32 - 1.0);
                let shade = if i == 0 || i == 4 { 0.5 } else { 1.0 };
                Vertex { at: Vec3::new(x, sunk, z), colour: shaded(STAVE_END, tint * shade), uv: [x * 2.0, z * 1.5 + tint] }
            });
        }
    }
    for (band, y) in [-0.405f32, -0.19, 0.19, 0.405].into_iter().enumerate() {
        let profile: &[(f32, f32)] = if is_far { &[(-HOOP_HALF_M, 0.0065), (HOOP_HALF_M, 0.0065)] } else { &[(-HOOP_HALF_M, 0.0015), (-HOOP_HALF_M, 0.0065), (HOOP_HALF_M, 0.0065), (HOOP_HALF_M, 0.0015)] };
        for (strip, pair) in profile.windows(2).enumerate() {
            let inside_y = if is_far { y } else { y + [0.02, 0.0, -0.02][strip] };
            iron.sheet(Vec3::new(0.0, inside_y, 0.0), hoop_sides, 1, |i, j| {
                let (dy, out) = pair[j];
                let third = i % hoop_sides * 18 / hoop_sides;
                let rust = chance(third as i32, band as i32, variant + 17);
                Vertex { at: round(i as f32 / hoop_sides as f32 * TAU, bulge(y + dy) + out, y + dy), colour: mixed(HOOP, RUST, rust), uv: [i as f32 / hoop_sides as f32 * 6.0, dy * 4.0] }
            });
        }
    }
    vec![(Skin::Wood, wood), (Skin::Iron, iron)]
}

impl Form {
    fn turn_inside_out(&mut self, from_index: usize) {
        let faces = self.indices[from_index..].to_vec();
        for (slot, face) in self.indices[from_index..].chunks_exact_mut(3).zip(faces.chunks_exact(3)) {
            slot.copy_from_slice(&[face[0], face[2], face[1]]);
        }
        let mut touched = faces;
        touched.sort_unstable();
        touched.dedup();
        touched.into_iter().for_each(|k| self.normals[k as usize] *= -1.0);
    }
}

fn log(variant: i32, detail: Detail) -> Vec<(Skin, Form)> {
    let is_far = detail == Detail::Far;
    let mut wood = Form::default();
    let half = 1.3f32;
    let phase = variant as f32 * 2.1;
    let stripped = [0.85f32, 0.35, 0.6][variant as usize % 3];
    let bend = move |y: f32| Vec3::new(0.035 * (y * 1.3 + phase).sin(), 0.0, 0.025 * (y * 1.9 - phase).cos());
    let groove = move |a: f32, y: f32| if is_far { 2.0 / PI } else { (9.0 * a + 1.7 * (y * 2.3 + phase).sin()).sin().abs() };
    let radius = move |a: f32, y: f32| {
        let ridges = 0.030 * groove(a, y) + if is_far { 0.0 } else { 0.018 * (17.0 * a - 3.0 * y + phase).sin() };
        let lumps = 0.05 * (2.0 * a + y * 1.7 + phase).sin() + 0.035 * (3.0 * a - y * 2.9).sin();
        let worn = 1.0 - 0.12 * stepped(1.12, 1.3, y.abs());
        0.153 * (1.0 + ridges + lumps) * (1.0 - 0.06 * y / 1.3) * worn
    };
    let (around, along) = if is_far { (14usize, 8usize) } else { (36, 30) };
    wood.sheet(Vec3::ZERO, around, along, |i, j| {
        let a = (i % around) as f32 / around as f32 * TAU;
        let y = half * (2.0 * j as f32 / along as f32 - 1.0);
        let patch = 0.5 + 0.5 * ((a * 2.0 + y * 1.6 + phase).sin() * (y * 2.7 - a + phase).cos());
        let bare = stepped(0.32, 0.5, patch * 0.6 + stripped * 0.4 + 0.25 * stepped(0.9, 1.3, y.abs()));
        let groove = groove(a, y);
        let colour = mixed(shaded(BARK, 0.6 + 0.6 * groove), shaded(DRIFTWOOD, 0.82 + 0.2 * groove), bare);
        Vertex { at: bend(y) + round(a, radius(a, y), y), colour, uv: [i as f32 / around as f32 * 2.0, y * 0.9] }
    });
    for side in [-1.0f32, 1.0] {
        let y = half * side;
        wood.sheet(Vec3::ZERO, around, if is_far { 2 } else { 7 }, |i, j| {
            let share = if is_far { [0.0, 0.88, 1.0][j] } else { j as f32 / 7.0 };
            let a = (i % around) as f32 / around as f32 * TAU;
            let ring = if is_far { 0.9 } else if j % 2 == 0 { 0.8 } else { 1.0 };
            let colour = mixed(shaded(CUT, ring), shaded(BARK, 0.9), stepped(0.9, 1.0, share));
            let hollow = Vec3::Y * side * 0.012 * (1.0 - share) * (3.0 * a + phase).sin();
            Vertex { at: bend(y) + round(a, radius(a, y) * share, y) + hollow, colour, uv: [a.cos() * share * 0.3, a.sin() * share * 0.3] }
        });
    }
    for stub in 0..2 + variant.rem_euclid(2) {
        let (y, turn) = (-0.85 + 0.75 * stub as f32 + 0.2 * chance(stub, variant, 21), TAU * chance(stub, variant, 22));
        let (thick, long) = (0.024 + 0.014 * chance(stub, variant, 23), 0.05 + 0.05 * chance(stub, variant, 24));
        let out = Vec3::new(turn.cos(), 0.45, turn.sin()).normalize();
        let side = out.any_orthonormal_vector();
        let other = out.cross(side);
        let base = bend(y) + round(turn, 0.125, y);
        let (sides, tip) = if is_far { (5usize, 1usize) } else { (10, 3) };
        let shape: &[(f32, f32)] = if is_far { &[(0.0, 1.5), (1.0, 0.85), (1.0, 0.0)] } else { &[(0.0, 1.5), (0.35, 1.05), (0.7, 0.95), (1.0, 0.85), (1.0, 0.45), (1.0, 0.0)] };
        wood.sheet(base + out * long * 0.5, sides, shape.len() - 1, |i, j| {
            let a = (i % sides) as f32 / sides as f32 * TAU;
            let (reach, wide) = shape[j];
            let colour = if j > tip { CUT } else { mixed(BARK, DRIFTWOOD, stripped) };
            Vertex { at: base + out * (0.03 + long) * reach + (side * a.cos() + other * a.sin()) * thick * wide, colour, uv: [i as f32 / sides as f32, reach * 0.2] }
        });
    }
    vec![(Skin::Wood, wood)]
}

fn crate_box(variant: i32, detail: Detail) -> Vec<(Skin, Form)> {
    let is_far = detail == Detail::Far;
    let bevel = if is_far { 0.0 } else { 0.003 };
    let (mut wood, mut iron) = (Form::default(), Form::default());
    let (wide, tall) = (0.21f32, 0.31f32);
    let tint = |a: i32, b: i32| shaded(mixed(PLANK, DRIFTWOOD, 0.5 * chance(a, b, variant + 31)), 0.74 + 0.4 * chance(a, b, variant + 32));
    wood.board(Vec3::ZERO, Vec3::new(wide - 0.026, tall - 0.026, wide - 0.026), bevel, shaded(PLANK, 0.12), 0.0);
    for face in 0..4 {
        let turn = Quat::from_rotation_y(face as f32 * PI / 2.0);
        let laid = |middle: Vec3, half: Vec3| (turn * middle, (turn * half).abs());
        for plank in 0..4 {
            let x = (plank as f32 - 1.5) * (2.0 * (wide - 0.012) / 4.0);
            let skew = 0.0025 * (chance(face, plank, variant + 33) - 0.5);
            let (middle, half) = laid(Vec3::new(x, skew, wide - 0.021 + skew), Vec3::new((wide - 0.012) / 4.0 - 0.003, tall - 0.016, 0.009));
            wood.board(middle, half, bevel, tint(face * 8 + plank, 1), chance(face, plank, 34));
        }
        for (batten, y) in [-0.255f32, 0.255].into_iter().enumerate() {
            let (middle, half) = laid(Vec3::new(0.0, y, wide - 0.006), Vec3::new(wide - 0.0005 - 0.012 * (face % 2) as f32, 0.036, 0.0065));
            wood.board(middle, half, bevel, tint(face * 8 + batten as i32, 2), chance(face, batten as i32, 35));
            for nail in 0..if is_far { 0 } else { 4 } {
                let x = (nail as f32 - 1.5) * (2.0 * (wide - 0.012) / 4.0);
                let up = 0.014 * if (nail + batten) % 2 == 0 { 1.0 } else { -1.0 };
                let (middle, half) = laid(Vec3::new(x, y + up, wide + 0.0005), Vec3::new(0.0045, 0.0045, 0.0015));
                iron.board(middle, half, 0.001, NAIL, 0.0);
            }
        }
    }
    for side in [-1.0f32, 1.0] {
        for plank in 0..4 {
            let x = (plank as f32 - 1.5) * (2.0 * (wide - 0.014) / 4.0);
            wood.board(Vec3::new(x, side * (tall - 0.010), 0.0), Vec3::new((wide - 0.014) / 4.0 - 0.003, 0.010, wide - 0.014), bevel, tint(40 + plank, side as i32 + 5), chance(plank, side as i32, 36));
        }
    }
    if is_far { vec![(Skin::Wood, wood)] } else { vec![(Skin::Wood, wood), (Skin::Iron, iron)] }
}

fn coconut(variant: i32, detail: Detail) -> Vec<(Skin, Form)> {
    let is_far = detail == Detail::Far;
    let mut husk = Form::default();
    let phase = variant as f32 * 1.7;
    let (around, along, leaf_cells) = if is_far { (12usize, 7usize, 2usize) } else { (30, 18, 4) };
    let fine = if is_far { 0.0 } else { 1.0 };
    husk.sheet(Vec3::ZERO, around, along, |i, j| {
        let a = (i % around) as f32 / around as f32 * TAU;
        let polar = j as f32 / along as f32 * PI;
        let (level, y) = (polar.sin(), -polar.cos());
        let reach = 0.106 * (1.0 + 0.055 * (3.0 * a + phase).cos() * level + fine * 0.012 * (11.0 * a + 4.0 * y).sin() * level);
        let fibre = 0.5 + fine * 0.5 * (23.0 * a + 2.0 * (y * 5.0 + phase).sin()).sin();
        let weathered = stepped(-0.2, 0.9, (a + phase).cos() * 0.6 + y * 0.5);
        let colour = mixed(shaded(HUSK, 0.72 + 0.4 * fibre), HUSK_PALE, weathered * 0.7);
        let colour = mixed(colour, shaded(HUSK, 0.45), stepped(0.86, 0.97, y));
        Vertex { at: round(a, reach * level, y * reach * 1.09), colour, uv: [i as f32 / around as f32 * 3.0, y * 0.7] }
    });
    for leaf in 0..3 {
        let a = (leaf as f32 / 3.0) * TAU + phase;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        husk.sheet(Vec3::new(0.0, 0.03, 0.0), leaf_cells, leaf_cells, |i, j| {
            let (across, away) = (2.0 * i as f32 / leaf_cells as f32 - 1.0, j as f32 / leaf_cells as f32);
            let wide = 0.026 * (1.0 - away * away * 0.7);
            let lift = 0.121 - 0.030 * away * away - 0.006 * across * across;
            Vertex { at: out * (0.052 * away) + side * across * wide + Vec3::Y * lift, colour: shaded(HUSK_PALE, 0.55 + 0.35 * away), uv: [across * 0.2, away * 0.3] }
        });
    }
    vec![(Skin::Husk, husk)]
}

fn buoy(variant: i32, detail: Detail) -> Vec<(Skin, Form)> {
    let (mut paint, mut iron) = (Form::default(), Form::default());
    let (around, along) = (40usize, 26usize);
    let (skip, post_rows, rows): (usize, usize, Vec<usize>) = match detail {
        Detail::Near => (1, 4, (0..=along).collect()),
        Detail::Far => (2, 1, vec![0, 4, 9, 13, 14, 16, 17, 21, 26]),
    };
    let radius = 0.36f32;
    paint.sheet(Vec3::ZERO, around / skip, rows.len() - 1, |i, j| {
        let (i, j) = (i * skip, rows[j]);
        let a = (i % around) as f32 / around as f32 * TAU;
        let polar = j as f32 / along as f32 * PI;
        let y = -polar.cos() * radius;
        let banded = if (0.02..0.15).contains(&y) { WHITE } else { RED };
        let streak = stepped(0.55, 0.9, chance((i % around) as i32 / 2, variant, 41)) * stepped(0.3, -0.1, y);
        let fouled = stepped(-0.06, -0.19, y + 0.02 * (5.0 * a).sin());
        let colour = mixed(mixed(shaded(banded, 0.85 + 0.15 * chance(i as i32 % 40, j as i32, 42)), RUST, streak * 0.55), WEED, fouled);
        Vertex { at: round(a, polar.sin() * radius, y), colour, uv: [i as f32 / 10.0, y] }
    });
    let lathe = |form: &mut Form, middle: f32, colour: Colour, sides: usize, profile: &[(f32, f32)]| {
        form.sheet(Vec3::new(0.0, middle, 0.0), sides / skip, profile.len() - 1, |i, j| {
            let i = i * skip;
            let (reach, y) = profile[j];
            let rust = 0.4 * chance((i % sides) as i32, j as i32, 43 + variant);
            Vertex { at: round((i % sides) as f32 / sides as f32 * TAU, reach, y), colour: mixed(colour, RUST, rust), uv: [i as f32 / sides as f32, y * 2.0] }
        });
    };
    lathe(&mut iron, 0.0, HOOP, 40, &[(0.350, -0.012), (0.386, -0.012), (0.392, 0.0), (0.386, 0.012), (0.350, 0.012)]);
    lathe(&mut iron, 0.36, HOOP, 20, &[(0.080, 0.340), (0.085, 0.365), (0.030, 0.375), (0.0, 0.375)]);
    lathe(&mut iron, 0.6, HOOP, 12, &[(0.018, 0.360), (0.016, 0.800), (0.0, 0.800)]);
    lathe(&mut iron, -0.38, HOOP, 14, &[(0.055, -0.350), (0.050, -0.395), (0.022, -0.410), (0.0, -0.410)]);
    lathe(&mut paint, 0.85, LAMP, 16, &[(0.0, 0.795), (0.050, 0.795), (0.054, 0.815), (0.054, 0.885), (0.040, 0.915), (0.0, 0.925)]);
    for post in 0..3 {
        let a = post as f32 / 3.0 * TAU;
        let (foot, head) = (round(a, 0.200, 0.290), round(a, 0.020, 0.640));
        let along_post = (head - foot).normalize();
        let side = along_post.any_orthonormal_vector();
        let other = along_post.cross(side);
        iron.sheet((foot + head) * 0.5, 8 / skip, post_rows, |i, j| {
            let (i, j) = (i * skip, j * 4 / post_rows);
            let turn = (i % 8) as f32 / 8.0 * TAU;
            Vertex { at: foot.lerp(head, j as f32 / 4.0) + (side * turn.cos() + other * turn.sin()) * 0.009, colour: mixed(HOOP, RUST, 0.5 * chance(post, j as i32, 44)), uv: [i as f32 / 8.0, j as f32 / 4.0] }
        });
    }
    vec![(Skin::Paint, paint), (Skin::Iron, iron)]
}

pub fn forms(kind: Kind, variant: u32, detail: Detail) -> Vec<(Skin, Form)> {
    let variant = variant as i32;
    match kind {
        Kind::Barrel => barrel(variant, detail),
        Kind::Log => log(variant, detail),
        Kind::Crate => crate_box(variant, detail),
        Kind::Coconut => coconut(variant, detail),
        Kind::Buoy => buoy(variant, detail),
    }
}

pub fn variant_of(id: Id) -> u32 {
    mix3(id.0 as i32, (id.0 >> 7) as i32, 51) % VARIANTS
}

pub fn grain() -> Image {
    let lattice = |x: usize, y: usize, wide: usize, tall: usize, salt: i32| chance((x % wide) as i32, (y % tall) as i32, salt);
    let noise = |u: f32, v: f32, wide: usize, tall: usize, salt: i32| {
        let (x, y) = (u * wide as f32, v * tall as f32);
        let (i, j) = (x as usize, y as usize);
        let (s, t) = (stepped(0.0, 1.0, x.fract()), stepped(0.0, 1.0, y.fract()));
        let row = |j: usize| lattice(i, j, wide, tall, salt) * (1.0 - s) + lattice(i + 1, j, wide, tall, salt) * s;
        row(j) * (1.0 - t) + row(j + 1) * t
    };
    let mut level: Vec<f32> = (0..GRAIN_SIDE * GRAIN_SIDE)
        .map(|n| {
            let (u, v) = ((n % GRAIN_SIDE) as f32 / GRAIN_SIDE as f32, (n / GRAIN_SIDE) as f32 / GRAIN_SIDE as f32);
            let streaks = 0.5 * noise(u, v, 64, 3, 61) + 0.3 * noise(u, v, 24, 2, 62) + 0.2 * noise(u, v, 64, 24, 63);
            let split = stepped(0.80, 0.94, noise(u, v, 32, 2, 64));
            (0.62 + 0.42 * streaks) * (1.0 - 0.45 * split)
        })
        .collect();
    let mut side = GRAIN_SIDE;
    let mut data = Vec::new();
    let mut levels = 0;
    loop {
        data.extend(level.iter().flat_map(|c| {
            let c = (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            [c, c, c, 255]
        }));
        levels += 1;
        if side == 1 {
            break;
        }
        let half = side / 2;
        level = (0..half * half).map(|n| (n % half * 2, n / half * 2)).map(|(x, y)| (level[y * side + x] + level[y * side + x + 1] + level[(y + 1) * side + x] + level[(y + 1) * side + x + 1]) / 4.0).collect();
        side = half;
    }
    let size = Extent3d { width: GRAIN_SIDE as u32, height: GRAIN_SIDE as u32, depth_or_array_layers: 1 };
    let mut image = Image::new_fill(size, TextureDimension::D2, &[255; 4], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

pub fn material(skin: Skin, wetness: f32, grain: &Handle<Image>) -> StandardMaterial {
    let (darkens, dry_rough, wet_rough, metallic) = match skin {
        Skin::Wood => (0.46, 0.88, 0.34, 0.0),
        Skin::Iron => (0.25, 0.62, 0.28, 0.75),
        Skin::Husk => (0.42, 0.95, 0.42, 0.0),
        Skin::Paint => (0.14, 0.46, 0.14, 0.0),
    };
    let lit = 1.0 - darkens * wetness;
    StandardMaterial {
        base_color: Color::linear_rgb(lit, lit, lit),
        base_color_texture: Some(grain.clone()),
        perceptual_roughness: dry_rough + (wet_rough - dry_rough) * wetness,
        metallic,
        reflectance: 0.35 + 0.12 * wetness,
        ..default()
    }
}
