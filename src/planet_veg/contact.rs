use bevy::asset::Assets;
use bevy::math::DVec3;
use bevy::prelude::{Image, Query, Res, ResMut, Resource, Transform, With};

use super::contact_field::ContactField;
use super::context::ChunkFrame;
use super::gpu::draw::VegCamera;
use super::rock::RockInstance;
use super::stream::VegStream;
use super::tree::TreeInstance;
use crate::height::planet_frame::anchor_basis;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_material::terrain::{TerrainMaterial, TerrainMaterialHandle};

const ROCK_RADIUS_PER_SCALE: f64 = 0.5;
const ROCK_STRENGTH: f64 = 0.7;
const TREE_RADIUS_PER_SCALE: f64 = 0.6;
const TREE_STRENGTH: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactStamp {
    pub at: DVec3,
    pub radius: f64,
    pub strength: f64,
}

pub fn chunk_point(frame: &ChunkFrame, local: [f32; 3]) -> DVec3 {
    let basis = &frame.basis;
    let up = frame.surface_base() + f64::from(local[1]);
    DVec3::from(basis.up) * up + DVec3::from(basis.east) * f64::from(local[0]) + DVec3::from(basis.north) * f64::from(local[2])
}

pub fn rock_stamps(frame: &ChunkFrame, rocks: &[RockInstance]) -> Vec<ContactStamp> {
    rocks
        .iter()
        .map(|rock| ContactStamp { at: chunk_point(frame, rock.pos), radius: f64::from(rock.scale) * ROCK_RADIUS_PER_SCALE, strength: ROCK_STRENGTH })
        .collect()
}

pub fn tree_stamps(frame: &ChunkFrame, trees: &[TreeInstance]) -> Vec<ContactStamp> {
    trees
        .iter()
        .map(|tree| ContactStamp { at: chunk_point(frame, tree.pos), radius: f64::from(tree.scale) * TREE_RADIUS_PER_SCALE, strength: TREE_STRENGTH })
        .collect()
}

#[derive(Resource, Default)]
pub struct ContactOcclusion {
    pub field: ContactField,
    seen: Option<u64>,
}

pub fn update_contact_occlusion(
    stream: Res<VegStream>,
    origin: Res<FloatingOrigin>,
    camera: Query<&Transform, With<VegCamera>>,
    mut occlusion: ResMut<ContactOcclusion>,
    handle: Option<Res<TerrainMaterialHandle>>,
    materials: Option<ResMut<Assets<TerrainMaterial>>>,
    images: Option<ResMut<Assets<Image>>>,
) {
    let (Ok(camera), Some(handle), Some(mut materials), Some(mut images)) = (camera.single(), handle, materials, images) else { return };
    let Some(contact_image) = materials.get(&handle.0).map(|material| material.extension.contact.clone()) else { return };
    let eye = origin.to_world(camera.translation);
    let dir = eye.normalize();
    let basis = anchor_basis(dir.to_array());
    let (east, north) = (DVec3::from(basis.east), DVec3::from(basis.north));
    let centre = dir * stream.radius();
    let anchored = occlusion.field.anchor(centre, east, north);
    let version = stream.contact_version();
    if anchored || occlusion.seen != Some(version) {
        occlusion.seen = Some(version);
        occlusion.field.clear();
        for stamp in stream.contact_stamps() {
            occlusion.field.darken_world(stamp.at, stamp.radius, stamp.strength);
        }
    }
    if occlusion.field.take_dirty() {
        if let Some(mut image) = images.get_mut(&contact_image) {
            image.data = Some(occlusion.field.texels().to_vec());
        }
    }
    let origin_xz = occlusion.field.origin();
    let wanted = [
        origin.to_local(centre).extend(1.0),
        east.as_vec3().extend(origin_xz[0] as f32),
        north.as_vec3().extend(origin_xz[1] as f32),
    ];
    if let Some(mut material) = materials.get_mut(&handle.0) {
        let params = &mut material.extension.params;
        if params.contact_centre != wanted[0] || params.contact_east != wanted[1] || params.contact_north != wanted[2] {
            params.contact_centre = wanted[0];
            params.contact_east = wanted[1];
            params.contact_north = wanted[2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_veg::context::fixture::context;
    use crate::planet_veg::rock::{CHUNK_M as ROCK_CHUNK_M, place_rock_chunk};
    fn unit(d: [f64; 3]) -> [f64; 3] {
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        [d[0] / n, d[1] / n, d[2] / n]
    }

    #[test]
    fn a_rock_stamp_in_chunk_coordinates_lands_in_the_expected_cell_after_a_recentre() {
        let ctx = context();
        let lattice = ctx.lattice(ROCK_CHUNK_M, crate::planet_veg::tree::GRID);
        let directions = [[0.3, 0.7, 0.2], [-0.6, 0.4, 0.5], [0.1, -0.8, 0.5], [0.9, 0.2, -0.3], [-0.2, 0.3, -0.9]];
        let (key, rock) = directions
            .iter()
            .flat_map(|dir| {
                let centre = lattice.chunk_key_of_dir(unit(*dir)) as u64;
                (0..600u64).flat_map(move |step| [centre.wrapping_add(step), centre.wrapping_sub(step)])
            })
            .find_map(|key| place_rock_chunk(&ctx, key).first().copied().map(|rock| (key, rock)))
            .expect("a placed rock near one of the probe directions");
        let frame = ctx.chunk_frame(&lattice, key);
        let at = chunk_point(&frame, rock.pos);
        let world = frame.local_to_world(f64::from(rock.pos[0]), f64::from(rock.pos[1]), f64::from(rock.pos[2]));
        for axis in 0..3 {
            assert!((at[axis] - world[axis]).abs() < 1e-6, "axis {axis}: {} vs {}", at[axis], world[axis]);
        }
        let dir = at.normalize();
        let basis = anchor_basis(dir.to_array());
        let mut field = ContactField::default();
        field.anchor(dir * ctx.radius, DVec3::from(basis.east), DVec3::from(basis.north));
        let plane = [DVec3::from(basis.east).dot(at - field.centre()), DVec3::from(basis.north).dot(at - field.centre())];
        let expected = (((plane[0] - field.origin()[0]).floor()) as usize, ((plane[1] - field.origin()[1]).floor()) as usize);
        field.darken_world(at, f64::from(rock.scale) * ROCK_RADIUS_PER_SCALE, ROCK_STRENGTH);
        assert_eq!(field.cell_of(at), Some(expected));
        assert!(field.sample(at) < 1.0);
    }
}
