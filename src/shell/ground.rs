use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::seam::{EngineHandle, Terrain};
use crate::engine::ground_splat::{self, ControlMap, Layer};
use crate::engine::grid::Grid;
use crate::engine::heightfield::Heightfield;

pub const GROUND_RES: usize = 16;
pub const GROUND_UV_PER_CELL: f64 = 0.25;
const TINTS: [[f64; 3]; 4] = [[0.5, 0.5, 0.5], [1.92, 1.36, 1.35], [1.0, 1.0, 1.0], [0.7, 0.7, 0.7]];
const COLOUR_PATHS: [&str; 4] = ["rts/textures/grass.jpg", "rts/textures/grass_b_256.jpg", "rts/textures/lane_earth_256.jpg", "rts/textures/rock024_color.jpg"];
const DISP_PATHS: [&str; 4] = ["rts/textures/grass_disp.jpg", "rts/textures/grass_b_256_disp.jpg", "rts/textures/lane_disp.jpg", "rts/textures/rock024_disp.jpg"];

#[derive(Resource)]
pub struct GroundTextures {
    colour: [Handle<Image>; 4],
    disp: [Handle<Image>; 4],
}

#[derive(Resource)]
pub struct TerrainImage {
    pub handle: Handle<Image>,
    pub baked: bool,
}

pub fn load_textures(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(GroundTextures {
        colour: COLOUR_PATHS.map(|path| asset_server.load(path)),
        disp: DISP_PATHS.map(|path| asset_server.load(path)),
    });
}

pub fn bake_terrain(mut terrain: ResMut<TerrainImage>, textures: Res<GroundTextures>, engine: Res<EngineHandle>, mut images: ResMut<Assets<Image>>) {
    if terrain.baked {
        return;
    }
    let Some(image) = bake_image(&engine.0.terrain(), &textures, &images) else { return };
    images.insert(terrain.handle.id(), image);
    terrain.baked = true;
}

fn layers<'a>(handles: &[Handle<Image>; 4], images: &'a Assets<Image>) -> Option<[Layer<'a>; 4]> {
    let mut out: Vec<Layer<'a>> = Vec::with_capacity(4);
    for handle in handles {
        let image = images.get(handle)?;
        let data = image.data.as_deref()?;
        let size = image.texture_descriptor.size;
        out.push((data, size.width as usize, size.height as usize));
    }
    out.try_into().ok()
}

fn bake_image(terrain: &Terrain, textures: &GroundTextures, images: &Assets<Image>) -> Option<Image> {
    if terrain.w == 0 || terrain.h == 0 {
        return None;
    }
    let colour = layers(&textures.colour, images)?;
    let disp = layers(&textures.disp, images)?;
    let grid = Grid {
        w: terrain.w,
        h: terrain.h,
        flags: terrain.flags.clone(),
        heights: terrain.heights.clone(),
        height_step: terrain.height_step,
        tiles: terrain.tiles.clone(),
    };
    let control: ControlMap = ground_splat::control_map(&grid);
    let field = Heightfield::from_grid(&grid);
    let mut rgba = ground_splat::bake(&control, colour, Some(disp), TINTS, GROUND_RES, GROUND_UV_PER_CELL, (terrain.w as f64, terrain.h as f64));
    shade_by_slope(&mut rgba, terrain.w, GROUND_RES, &field);
    let (width, height) = (terrain.w * GROUND_RES, terrain.h * GROUND_RES);
    let (mipped, levels) = ground_splat::mip_chain(&rgba, width, height);
    let mut image = Image::new(
        Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        mipped,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mipmap_filter: ImageFilterMode::Linear, ..ImageSamplerDescriptor::linear() });
    Some(image)
}

pub fn shade_by_slope(rgba: &mut [u8], cells_w: usize, res: usize, field: &Heightfield) {
    let texels_w = cells_w * res;
    for (i, texel) in rgba.chunks_exact_mut(4).enumerate() {
        let (bx, by) = (i % texels_w, i / texels_w);
        let (cx, cy) = ((bx / res).min(field.w - 1), (by / res).min(field.h - 1));
        let factor = ground_splat::slope_factor(ground_splat::sun_diffuse(cell_normal(field, cx, cy)));
        for channel in &mut texel[..3] {
            *channel = (f64::from(*channel) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn cell_normal(field: &Heightfield, x: usize, y: usize) -> [f64; 3] {
    let east = f64::from(field.corner(x + 1, y) + field.corner(x + 1, y + 1));
    let west = f64::from(field.corner(x, y) + field.corner(x, y + 1));
    let south = f64::from(field.corner(x, y + 1) + field.corner(x + 1, y + 1));
    let north = f64::from(field.corner(x, y) + field.corner(x + 1, y));
    let (dx, dz) = ((east - west) / 2.0, (south - north) / 2.0);
    let n = [-dx, 1.0, -dz];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    [n[0] / length, n[1] / length, n[2] / length]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_field_leaves_the_texels_unchanged() {
        let flat = Heightfield { w: 2, h: 2, corners: vec![0.0; 9] };
        let mut rgba = [100, 150, 200, 255].repeat(2 * 4 * 2 * 4);
        shade_by_slope(&mut rgba, 2, 4, &flat);
        assert!(rgba.chunks_exact(4).all(|t| t == [100, 150, 200, 255]), "flat ground keeps its colour");
    }

    #[test]
    fn a_slope_facing_the_sun_is_brighter_and_keeps_alpha() {
        let slope = Heightfield { w: 1, h: 1, corners: vec![0.0, -0.5, 0.0, -0.5] };
        let mut rgba = [100, 100, 100, 255].repeat(2 * 2);
        shade_by_slope(&mut rgba, 1, 2, &slope);
        assert!(rgba.chunks_exact(4).all(|t| t[0] > 100 && t[3] == 255), "sun side lifted: {:?}", &rgba[..4]);
    }
}
