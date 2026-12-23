use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use jayzee_world::hash::mix3;
use std::f32::consts::TAU;

pub const VARIANTS: usize = 3;
const AROUND: usize = 14;
const RINGS: usize = 18;
const ROPE_FROM: f32 = 0.945;
const ROPE_TURNS: f32 = 4.0;

fn dice(a: usize, b: usize, variant: usize) -> f32 {
    (mix3(a as i32, b as i32, variant as i32 + 41) & 0xffff) as f32 / 65_535.0
}

fn along(ring: usize) -> f32 {
    if ring < 9 { ring as f32 / 9.0 * ROPE_FROM } else { ROPE_FROM + (ring - 9) as f32 / (RINGS - 10) as f32 * (1.0 - ROPE_FROM) }
}

fn point(ring: usize, spoke: usize, variant: usize) -> Vec3 {
    let up = along(ring);
    let turn = spoke as f32 / AROUND as f32 * TAU;
    let groove = 1.0 - 0.13 * dice(spoke % AROUND, 0, variant) - 0.05 * dice(spoke % AROUND, ring / 3 + 1, variant);
    let knot = 1.0 + 0.16 * (-((up - 0.35 - 0.3 * dice(1, 2, variant)) * 14.0).powi(2)).exp() * (turn + variant as f32).cos().max(0.0);
    let is_rope = (ROPE_FROM..0.995).contains(&up);
    let rope = 1.18 + 0.1 * ((up - ROPE_FROM) / (1.0 - ROPE_FROM) * ROPE_TURNS * TAU + turn).sin();
    let reach = (1.08 - 0.26 * up) * if is_rope { rope } else { groove * knot };
    let bow = (up * std::f32::consts::PI).sin();
    let bend = Vec2::from_angle(dice(3, 4, variant) * TAU) * (0.7 * bow);
    Vec3::new(turn.cos() * reach + bend.x, up, turn.sin() * reach + bend.y)
}

pub fn post_mesh(variant: usize) -> Mesh {
    let index = |ring: usize, spoke: usize| (ring * AROUND + spoke % AROUND) as u16;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(RINGS * AROUND + 1);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(RINGS * AROUND + 1);
    for ring in 0..RINGS {
        for spoke in 0..AROUND {
            positions.push(point(ring, spoke, variant).to_array());
            let up = along(ring);
            let grain = 0.72 + 0.4 * dice(spoke, ring / 2 + 9, variant);
            let damp = 1.0 - 0.4 * (1.0 - (up - 0.2) * 5.0).clamp(0.0, 1.0);
            let wood = if (ROPE_FROM..0.995).contains(&up) { [0.42, 0.33, 0.2] } else { [0.36, 0.32, 0.27] };
            colors.push([wood[0] * grain * damp, wood[1] * grain * damp, wood[2] * grain * damp, 1.0]);
        }
    }
    let crown = positions.len() as u16;
    let top = point(RINGS - 1, 0, variant).lerp(point(RINGS - 1, AROUND / 2, variant), 0.5);
    positions.push([top.x, 1.004, top.z]);
    colors.push([0.3, 0.26, 0.2, 1.0]);
    let mut indices: Vec<u16> = Vec::new();
    for ring in 0..RINGS - 1 {
        for spoke in 0..AROUND {
            let (a, b, c, d) = (index(ring, spoke), index(ring, spoke + 1), index(ring + 1, spoke), index(ring + 1, spoke + 1));
            indices.extend([a, c, b, b, c, d]);
        }
    }
    for spoke in 0..AROUND {
        indices.extend([index(RINGS - 1, spoke), crown, index(RINGS - 1, spoke + 1)]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U16(indices))
        .with_computed_smooth_normals()
}

pub fn post_material() -> StandardMaterial {
    StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.93, metallic: 0.0, reflectance: 0.22, ..default() }
}
