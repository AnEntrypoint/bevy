use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;

pub const SLOPE_RANGE: f64 = 1.2;
const DETAIL_LAYERS: u32 = 4;
const CONTROL_LAYERS: u32 = 2;
const DETAIL_ANISOTROPY: u16 = 8;
const GROUND_SHADER: Handle<Shader> = uuid_handle!("5b0c7e94-21da-4f6b-b3c8-90e47a1d62f5");
const GROUND_SHADER_PATH: &str = "shaders/game/ground.wesl";
const GROUND_SHADER_SOURCE: &str = include_str!("../../assets/shaders/game/ground.wesl");

#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub struct GroundLook {
    bare: Vec4,
    cells: Vec2,
    painted: f32,
    unlit: f32,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundMaterial {
    #[uniform(0)]
    look: GroundLook,
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    control: Handle<Image>,
    #[texture(3, dimension = "2d_array")]
    #[sampler(4)]
    detail: Handle<Image>,
}

impl GroundMaterial {
    pub fn bare(colour: Color, unlit: bool, images: &mut Assets<Image>) -> GroundMaterial {
        let blank = |layers: u32| vec![255; layers as usize * 4];
        GroundMaterial {
            look: GroundLook { bare: colour.to_linear().to_vec4(), cells: Vec2::ONE, painted: 0.0, unlit: f32::from(u8::from(unlit)) },
            control: images.add(control_image(1, 1, blank(CONTROL_LAYERS))),
            detail: images.add(detail_image(1, 1, blank(DETAIL_LAYERS))),
        }
    }

    pub fn wears(&self, control: &Handle<Image>, detail: &Handle<Image>) -> bool {
        self.is_painted() && self.control == *control && self.detail == *detail
    }

    pub fn is_painted(&self) -> bool {
        self.look.painted > 0.5
    }

    pub fn undress(&mut self) {
        self.look.painted = 0.0;
    }

    pub fn wear(&mut self, cells: (usize, usize), control: Handle<Image>, detail: Handle<Image>) {
        self.look.cells = Vec2::new(cells.0 as f32, cells.1 as f32);
        self.look.painted = 1.0;
        self.control = control;
        self.detail = detail;
    }
}

impl Material for GroundMaterial {
    fn fragment_shader() -> ShaderRef {
        GROUND_SHADER.into()
    }

    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = Some(Face::Back);
        Ok(())
    }
}

pub struct GroundLookPlugin;

impl Plugin for GroundLookPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(GROUND_SHADER.id(), Shader::from_wesl(GROUND_SHADER_SOURCE, GROUND_SHADER_PATH));
        }
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default());
    }
}

fn layered(width: u32, height: u32, layers: u32, levels: u32, texels: Vec<u8>, sampler: ImageSamplerDescriptor) -> Image {
    let size = Extent3d { width, height, depth_or_array_layers: layers };
    let mut image = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(texels);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

pub fn control_image(width: usize, height: usize, texels: Vec<u8>) -> Image {
    layered(width as u32, height as u32, CONTROL_LAYERS, 1, texels, ImageSamplerDescriptor::linear())
}

pub fn detail_image(side: usize, levels: u32, texels: Vec<u8>) -> Image {
    let sampler = ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: DETAIL_ANISOTROPY,
        ..ImageSamplerDescriptor::linear()
    };
    layered(side as u32, side as u32, DETAIL_LAYERS, levels, texels, sampler)
}

pub fn packed_slope(factor: f64) -> [u8; 2] {
    ((factor / SLOPE_RANGE * 65535.0).round().clamp(0.0, 65535.0) as u16).to_be_bytes()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use bevy::asset::uuid::Uuid;
    use bevy::shader::{ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal, ValidateShader};
    use jayzee_engine::ground_splat as splat;
    use jayzee_planet::pipeline_budget::parse_shader_keys;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    use super::super::ground::{GROUND_RES, GROUND_UV_PER_CELL};
    use super::*;

    fn constant(name: &str) -> Vec<f64> {
        let line = GROUND_SHADER_SOURCE.lines().find(|line| [": f32 = ", " = "].iter().any(|after| line.starts_with(&format!("const {name}{after}")))).unwrap_or_else(|| panic!("no constant {name}"));
        let value = line.split('=').nth(1).expect("a value").trim().trim_end_matches(';');
        let inside = value.split_once('(').map_or(value, |(_, rest)| rest.trim_end_matches(')'));
        inside.split(',').map(|part| part.trim().parse().unwrap_or_else(|_| panic!("{name} is {value}"))).collect()
    }

    #[test]
    fn the_shader_blends_with_the_constants_of_the_baked_ground() {
        let wanted: [(&str, &[f64]); 21] = [
            ("UV_PER_CELL", &[GROUND_UV_PER_CELL]),
            ("TINT_GRASS", &splat::LAYER_TINTS[0]),
            ("TINT_DIRT", &splat::LAYER_TINTS[1]),
            ("TINT_LANE", &splat::LAYER_TINTS[2]),
            ("TINT_ROCK", &splat::LAYER_TINTS[3]),
            ("GRASS_LUMA", &splat::GRASS_LUMA),
            ("GRASS_SATURATION", &[splat::GRASS_SATURATION]),
            ("VARIANT_UV_SCALE", &[splat::VARIANT_UV_SCALE]),
            ("VARIANT_WARP", &[splat::VARIANT_WARP]),
            ("WARP_BROAD_X", &splat::WARP_BROAD_X),
            ("WARP_BROAD_Z", &splat::WARP_BROAD_Z),
            ("WARP_FINE_X", &splat::WARP_FINE_X),
            ("WARP_FINE_Z", &splat::WARP_FINE_Z),
            ("WARP_SHARES", &splat::WARP_SHARES),
            ("HEIGHT_BIAS", &[splat::HEIGHT_BIAS]),
            ("SPLAT_BAND", &[splat::SPLAT_BAND]),
            ("ROCK_LO", &[splat::ROCK_LO]),
            ("ROCK_HI", &[splat::ROCK_HI]),
            ("ROCK_DISP_SCALE", &[splat::ROCK_DISP_SCALE]),
            ("FLAT_LIGHT", &[splat::shade_on_flat_ground()]),
            ("SLOPE_RANGE", &[SLOPE_RANGE]),
        ];
        for (name, values) in wanted {
            let held = constant(name);
            assert_eq!(held.len(), values.len(), "{name}");
            assert!(held.iter().zip(values).all(|(a, b)| (a - b).abs() < 1e-7), "{name}: the shader has {held:?}, the bake {values:?}");
        }
        assert!(GROUND_RES <= 4, "the baked ground is for the board only");
    }

    #[test]
    fn a_packed_slope_reads_back_as_the_shader_reads_it() {
        for factor in [0.0, 0.4323, 1.0, 1.1322] {
            let [high, low] = packed_slope(factor);
            let read = (f64::from(high) / 255.0 * 65280.0 + f64::from(low) / 255.0 * 255.0) / 65535.0 * SLOPE_RANGE;
            assert!((read - factor).abs() < 2e-5, "{factor} reads back as {read}");
        }
        assert!(splat::slope_factor(1.0) < SLOPE_RANGE, "the steepest sunny slope fits the range");
    }

    fn library_files(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a shader folder").map(|entry| entry.expect("an entry").path()) {
            if entry.is_dir() {
                library_files(&entry, found);
            } else if entry.extension().is_some_and(|extension| extension == "wesl") {
                found.push(entry);
            }
        }
    }

    fn checked(_: &(), source: ShaderCacheSource, _: &ValidateShader) -> Result<naga::Module, ShaderCacheError> {
        let ShaderCacheSource::Wgsl(source) = source else { panic!("the shaders are text") };
        let module = naga::front::wgsl::parse_str(&source).map_err(|error| ShaderCacheError::CreateShaderModule(error.emit_to_string(&source)))?;
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).map_err(|error| ShaderCacheError::CreateShaderModule(format!("{error:?}")))?;
        Ok(module)
    }

    fn pipeline_defs() -> Vec<ShaderDefVal> {
        let keys = parse_shader_keys(include_str!("../../crates/planet/src/planet_shader_keys.txt"));
        let (_, mut defs) = keys.into_iter().find(|(path, _)| path == "shaders/planet/terrain_material.wesl").expect("a mesh material in the key list");
        defs.retain(|def| !matches!(def, ShaderDefVal::Bool(name, _) if name == "VERTEX_UVS_B" || name == "ATLAS_FRAME"));
        defs.extend([("MAX_DIRECTIONAL_LIGHTS", 10), ("MAX_CASCADES_PER_LIGHT", 4), ("MAX_RECT_LIGHTS", 8), ("AVAILABLE_STORAGE_BUFFER_BINDINGS", 8)].map(|(name, count)| ShaderDefVal::UInt(name.into(), count)));
        defs.extend(["AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_3", "AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_6"].map(ShaderDefVal::from));
        defs
    }

    #[test]
    fn the_composed_ground_shader_is_valid_and_binds_what_the_material_gives() {
        let mut cache = ShaderCache::new((), checked);
        let mut count = 0;
        for name in ["bevy_pbr", "bevy_render", "bevy_core_pipeline"] {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor").join(name).join("src");
            let mut files = Vec::new();
            library_files(&root, &mut files);
            for file in files {
                let path = format!("embedded://{name}/{}", file.strip_prefix(&root).expect("under the root").to_string_lossy());
                cache.set_shader(AssetId::Uuid { uuid: Uuid::from_u128(1_000 + count) }, Shader::from_wesl(std::fs::read_to_string(&file).expect("a shader"), path));
                count += 1;
            }
        }
        cache.set_shader(GROUND_SHADER.id(), Shader::from_wesl(GROUND_SHADER_SOURCE, GROUND_SHADER_PATH));
        let module = cache.get(0, GROUND_SHADER.id(), &pipeline_defs()).unwrap_or_else(|error| panic!("{error}"));
        let info = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module).expect("checked before");
        let entry = module.entry_points.iter().position(|point| point.name == "fragment").expect("a fragment entry point");
        let used = info.get_entry_point(entry);
        let mut bound: Vec<u32> = module.global_variables.iter().filter(|(handle, _)| !used[*handle].is_empty()).filter_map(|(_, held)| held.binding.as_ref()).filter(|at| at.group == 3).map(|at| at.binding).collect();
        bound.sort_unstable();
        assert_eq!(bound, [0, 1, 2, 3, 4], "the ground reads its own five bindings and none of the standard material's");
    }
}
