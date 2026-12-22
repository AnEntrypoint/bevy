use super::budget::{TextureBudget, halved_to_budget, mip_chain, mip_levels};
use crate::planet_assets;
use crate::planet_lod::yield_slice::yield_slice;
use crate::planet_veg::species::{PartGeometry, SpeciesGeometry, TierGeometry, TIER_COUNT, load_species};
use crate::refusal::Refusal;
use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use bevy::render::render_resource::TextureFormat;
use std::path::{Path, PathBuf};

pub const BARK_UV_MARK: f32 = -1.0;
pub const TABLE_SPECIES: usize = 16;
pub const TABLE_BYTES: usize = TABLE_SPECIES * 48 + 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeLook {
    pub alpha_test: bool,
    pub tint: bool,
}

pub static TREE_SAMPLE_MODE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

impl Default for TreeLook {
    fn default() -> Self {
        Self { alpha_test: true, tint: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MergedGeometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerStack {
    pub size_px: u32,
    pub layers: u32,
    pub mips: u32,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeciesMaterial {
    pub bark_tint: [f32; 3],
    pub bark_layer: u32,
    pub leaf_tint: [f32; 3],
    pub leaf_layer: u32,
    pub bark_scale: [f32; 2],
    pub leaf_alpha_test: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeAssets {
    pub tiers: Vec<[MergedGeometry; TIER_COUNT]>,
    pub spheres: Vec<[f32; 4]>,
    pub bark: LayerStack,
    pub leaf: LayerStack,
    pub materials: Vec<SpeciesMaterial>,
    pub look: TreeLook,
}

const LEAF_ALPHA_TEST_FLOOR: f32 = 0.5;

fn refuse(name: &'static str, message: String) -> Refusal {
    Refusal { name, message }
}

fn bark_part(part: &PartGeometry) -> impl Iterator<Item = [f32; 2]> + '_ {
    part.uvs.iter().map(|uv| [BARK_UV_MARK - uv[0], uv[1]])
}

pub fn merge_tier(tier: &TierGeometry) -> MergedGeometry {
    let (branch, leaf) = (&tier.branch, &tier.leaf);
    let leaf_base = branch.vertex_count() as u32;
    MergedGeometry {
        positions: branch.positions.iter().chain(&leaf.positions).copied().collect(),
        normals: branch.normals.iter().chain(&leaf.normals).copied().collect(),
        uvs: bark_part(branch).chain(leaf.uvs.iter().copied()).collect(),
        indices: branch.indices.iter().copied().chain(leaf.indices.iter().map(|index| index + leaf_base)).collect(),
    }
}

fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

fn hex_to_linear(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| srgb_to_linear(((hex >> shift) & 255) as f32 / 255.0))
}

fn decode_rgba(path: &Path) -> Result<(Vec<u8>, u32), Refusal> {
    let bytes = planet_assets::read(path).map_err(|error| refuse("tree-texture-unreadable", format!("{}: {error}", path.display())))?;
    let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_owned();
    let image = Image::from_buffer(&bytes, ImageType::Extension(&extension), CompressedImageFormats::NONE, true, ImageSampler::Default, RenderAssetUsages::default())
        .map_err(|error| refuse("tree-texture-undecodable", format!("{}: {error}", path.display())))?;
    let (width, height) = (image.width(), image.height());
    let format = image.texture_descriptor.format;
    match (format, width == height, image.data) {
        (TextureFormat::Rgba8UnormSrgb, true, Some(data)) => Ok((data, width)),
        _ => Err(refuse("tree-texture-format", format!("{}: {format:?} {width}x{height}", path.display()))),
    }
}

async fn layer_stack(dir: &Path, files: &[PathBuf], max_px: u32) -> Result<LayerStack, Refusal> {
    let mut size_px = 0;
    let mut data = Vec::new();
    for file in files {
        yield_slice().await;
        let (rgba, source_px) = decode_rgba(&dir.join(file))?;
        yield_slice().await;
        let (rgba, budgeted_px) = halved_to_budget(rgba, source_px, max_px)?;
        if size_px != 0 && size_px != budgeted_px {
            return Err(refuse("tree-texture-sizes-differ", format!("{} is {budgeted_px} px beside {size_px} px", file.display())));
        }
        size_px = budgeted_px;
        data.extend(mip_chain(&rgba, budgeted_px));
    }
    Ok(LayerStack { size_px, layers: files.len() as u32, mips: mip_levels(size_px), data })
}

fn layer_of(files: &mut Vec<PathBuf>, file: &Path) -> u32 {
    let at = files.iter().position(|known| known == file).unwrap_or_else(|| {
        files.push(file.to_path_buf());
        files.len() - 1
    });
    at as u32
}

fn materials_and_files(species: &[SpeciesGeometry]) -> (Vec<SpeciesMaterial>, Vec<PathBuf>, Vec<PathBuf>) {
    let (mut bark_files, mut leaf_files) = (Vec::new(), Vec::new());
    let materials = species
        .iter()
        .map(|geometry| SpeciesMaterial {
            bark_tint: hex_to_linear(geometry.bark.tint),
            bark_layer: layer_of(&mut bark_files, &geometry.bark.maps.color),
            leaf_tint: hex_to_linear(geometry.leaf.tint),
            leaf_layer: layer_of(&mut leaf_files, &geometry.leaf.map),
            bark_scale: geometry.bark.texture_scale,
            leaf_alpha_test: geometry.leaf.alpha_test.max(LEAF_ALPHA_TEST_FLOOR),
        })
        .collect();
    (materials, bark_files, leaf_files)
}

const BAKED_LAYERS: &str = "tree_layers.bin";
const BAKED_MAGIC: &[u8; 4] = b"TLY1";

fn layer_key(files: &[PathBuf], max_px: u32) -> String {
    let names: Vec<String> = files.iter().map(|file| file.display().to_string()).collect();
    format!("{}|{max_px}", names.join("\n"))
}

fn push_slice(bytes: &mut Vec<u8>, slice: &[u8]) {
    bytes.extend_from_slice(&(slice.len() as u32).to_le_bytes());
    bytes.extend_from_slice(slice);
}

fn encode_baked(entries: &[(String, LayerStack)]) -> Vec<u8> {
    let mut bytes = BAKED_MAGIC.to_vec();
    bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (key, stack) in entries {
        push_slice(&mut bytes, key.as_bytes());
        for value in [stack.size_px, stack.layers, stack.mips] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        push_slice(&mut bytes, &stack.data);
    }
    bytes
}

fn read_u32(bytes: &mut &[u8]) -> Option<u32> {
    let (head, rest) = bytes.split_first_chunk::<4>()?;
    *bytes = rest;
    Some(u32::from_le_bytes(*head))
}

fn read_slice<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = read_u32(bytes)? as usize;
    if bytes.len() < length {
        return None;
    }
    let (head, rest) = bytes.split_at(length);
    *bytes = rest;
    Some(head)
}

fn decode_baked(mut bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Option<Vec<(String, LayerStack)>> {
    if bytes.get(..4)? != BAKED_MAGIC {
        return None;
    }
    bytes = &bytes[4..];
    let count = read_u32(&mut bytes)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let key = String::from_utf8(read_slice(&mut bytes)?.to_vec()).ok()?;
        let (size_px, layers, mips) = (read_u32(&mut bytes)?, read_u32(&mut bytes)?, read_u32(&mut bytes)?);
        let data = read_slice(&mut bytes)?;
        if wanted(&key) {
            entries.push((key, LayerStack { size_px, layers, mips, data: data.to_vec() }));
        }
    }
    Some(entries)
}

fn baked_stack(baked: &[u8], files: &[PathBuf], max_px: u32) -> Option<LayerStack> {
    let key = layer_key(files, max_px);
    decode_baked(baked, |known| known == key)?.pop().map(|(_, stack)| stack)
}

#[cfg(test)]
pub fn build_tree_assets(dir: &Path, budget: TextureBudget, look: TreeLook) -> Result<TreeAssets, Refusal> {
    bevy::tasks::block_on(build_tree_assets_sliced(dir, budget, look))
}

pub async fn build_tree_assets_sliced(dir: &Path, budget: TextureBudget, look: TreeLook) -> Result<TreeAssets, Refusal> {
    planet_assets::load(planet_assets::TREE_PACK).await;
    let species = load_species(dir);
    let baked = planet_assets::read(&dir.join(BAKED_LAYERS)).unwrap_or_default();
    planet_assets::unload(planet_assets::TREE_PACK);
    let species = species?;
    let (materials, bark_files, leaf_files) = materials_and_files(&species);
    let tiers = species.iter().map(|geometry| geometry.tiers.each_ref().map(merge_tier)).collect();
    let spheres = species.iter().map(|geometry| [geometry.sphere_centre[0], geometry.sphere_centre[1], geometry.sphere_centre[2], geometry.sphere_radius]).collect();
    let bark = match baked_stack(&baked, &bark_files, budget.bark_max_px) {
        Some(stack) => stack,
        None => layer_stack(dir, &bark_files, budget.bark_max_px).await?,
    };
    let leaf = match baked_stack(&baked, &leaf_files, budget.leaf_max_px) {
        Some(stack) => stack,
        None => layer_stack(dir, &leaf_files, budget.leaf_max_px).await?,
    };
    Ok(TreeAssets { tiers, spheres, bark, leaf, materials, look })
}

impl MergedGeometry {
    pub fn mean_edge_m(&self) -> f32 {
        let length = |a: u32, b: u32| {
            let (p, q) = (self.positions[a as usize], self.positions[b as usize]);
            ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
        };
        let triangles = self.indices.chunks_exact(3);
        let count = triangles.len().max(1) as f32;
        self.indices.chunks_exact(3).map(|tri| (length(tri[0], tri[1]) + length(tri[1], tri[2]) + length(tri[2], tri[0])) / 3.0).sum::<f32>() / count
    }
}

impl TreeAssets {
    pub fn tier_edges_m(&self) -> [f32; TIER_COUNT] {
        std::array::from_fn(|tier| self.tiers.iter().map(|tiers| tiers[tier].mean_edge_m()).fold(0.0, f32::max))
    }

    pub fn table_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(TABLE_BYTES);
        let mut push = |values: &[f32]| values.iter().for_each(|value| bytes.extend_from_slice(&value.to_le_bytes()));
        for material in &self.materials {
            push(&[material.bark_tint[0], material.bark_tint[1], material.bark_tint[2], material.bark_layer as f32]);
            push(&[material.leaf_tint[0], material.leaf_tint[1], material.leaf_tint[2], material.leaf_layer as f32]);
            push(&[material.bark_scale[0], material.bark_scale[1], material.leaf_alpha_test, 0.0]);
        }
        let padding = (TABLE_SPECIES - self.materials.len()) * 12;
        push(&vec![0.0; padding]);
        push(&[f32::from(u8::from(self.look.alpha_test)), f32::from(u8::from(self.look.tint)), f32::from(TREE_SAMPLE_MODE.load(std::sync::atomic::Ordering::Relaxed)), 0.0]);
        bytes
    }

    pub fn species_count(&self) -> usize {
        self.tiers.len()
    }
}

#[cfg(test)]
pub fn species_directory() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/planet/vegetation"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded() -> TreeAssets {
        build_tree_assets(&species_directory(), TextureBudget::default(), TreeLook::default()).unwrap()
    }

    #[test]
    #[ignore]
    fn print_tier_geometry() {
        let assets = build_tree_assets(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/planet/vegetation")), TextureBudget::default(), TreeLook::default()).unwrap();
        for (species, tiers) in assets.tiers.iter().enumerate() {
            let line: Vec<String> = tiers.iter().map(|tier| format!("{} tris edge {:.3} m", tier.indices.len() / 3, tier.mean_edge_m())).collect();
            println!("TIERS species {species}: {}", line.join(" | "));
        }
        println!("TIER_EDGES {:?}", assets.tier_edges_m());
    }

    #[test]
    fn merged_tiers_keep_every_vertex_and_triangle_and_mark_the_bark_uvs() {
        let species = load_species(&species_directory()).unwrap();
        let assets = loaded();
        assert_eq!(assets.species_count(), 15);
        for (geometry, tiers) in species.iter().zip(&assets.tiers) {
            for (tier, merged) in geometry.tiers.iter().zip(tiers) {
                let branch_vertices = tier.branch.vertex_count();
                assert_eq!(merged.positions.len(), branch_vertices + tier.leaf.vertex_count(), "{}", geometry.name);
                assert_eq!(merged.indices.len(), tier.branch.indices.len() + tier.leaf.indices.len(), "{}", geometry.name);
                assert!(merged.indices.iter().all(|index| (*index as usize) < merged.positions.len()), "{}", geometry.name);
                assert!(merged.uvs[..branch_vertices].iter().all(|uv| uv[0] < -0.5), "{} bark uvs", geometry.name);
                assert!(merged.uvs[branch_vertices..].iter().all(|uv| uv[0] > -0.5), "{} leaf uvs", geometry.name);
            }
        }
    }

    #[test]
    fn the_budget_sets_the_texture_sizes_and_the_layers_are_the_unique_files() {
        let assets = loaded();
        assert_eq!((assets.leaf.size_px, assets.bark.size_px), (128, 64));
        assert_eq!((assets.leaf.layers, assets.bark.layers), (4, 3));
        assert_eq!((assets.leaf.mips, assets.bark.mips), (8, 7));
        assert_eq!(assets.leaf.data.len() as u64, 4 * super::super::budget::mip_chain_bytes(128, 128));
        assert_eq!(assets.bark.data.len() as u64, 3 * super::super::budget::mip_chain_bytes(64, 64));
        let larger = build_tree_assets(&species_directory(), TextureBudget::new(256, 128).unwrap(), TreeLook::default()).unwrap();
        assert_eq!((larger.leaf.size_px, larger.bark.size_px), (256, 128));
    }

    #[test]
    fn the_material_table_carries_tints_layers_and_the_alpha_floor() {
        let assets = loaded();
        let species = load_species(&species_directory()).unwrap();
        assert!(assets.materials.iter().zip(&species).all(|(material, geometry)| material.leaf_alpha_test == geometry.leaf.alpha_test.max(0.5)));
        assert!(assets.materials.iter().all(|material| material.bark_layer < 3 && material.leaf_layer < 4));
        assert_eq!(assets.table_bytes().len(), TABLE_BYTES);
        let oak = &assets.materials[0];
        assert!((oak.leaf_tint[0] - srgb_to_linear(((14013901u32 >> 16) & 255) as f32 / 255.0)).abs() < 1e-6);
        assert_eq!(oak.bark_scale, [1.0, 10.0]);
    }
}

#[cfg(test)]
mod baked_layers {
    use super::*;

    fn decoded_entries() -> Vec<(String, LayerStack)> {
        let species = load_species(&species_directory()).unwrap();
        let (_, bark_files, leaf_files) = materials_and_files(&species);
        let budget = TextureBudget::default();
        let bark = bevy::tasks::block_on(layer_stack(&species_directory(), &bark_files, budget.bark_max_px)).unwrap();
        let leaf = bevy::tasks::block_on(layer_stack(&species_directory(), &leaf_files, budget.leaf_max_px)).unwrap();
        vec![(layer_key(&bark_files, budget.bark_max_px), bark), (layer_key(&leaf_files, budget.leaf_max_px), leaf)]
    }

    #[test]
    fn the_shipped_tree_layers_are_the_decoded_layers() {
        let decoded = decoded_entries();
        if std::env::var("BAKE_TREE_LAYERS").as_deref() == Ok("1") {
            std::fs::write(species_directory().join(BAKED_LAYERS), encode_baked(&decoded)).unwrap();
            return;
        }
        let shipped = decode_baked(&std::fs::read(species_directory().join(BAKED_LAYERS)).unwrap(), |_| true).expect("the shipped tree layers parse");
        assert!(shipped == decoded, "tree_layers.bin is stale: rerun with BAKE_TREE_LAYERS=1");
    }

    #[test]
    fn a_baked_stack_is_used_only_for_the_budget_and_files_it_was_baked_from() {
        let species = load_species(&species_directory()).unwrap();
        let (_, bark_files, _) = materials_and_files(&species);
        let budget = TextureBudget::default();
        let baked = std::fs::read(species_directory().join(BAKED_LAYERS)).unwrap();
        assert!(baked_stack(&baked, &bark_files, budget.bark_max_px).is_some());
        assert!(baked_stack(&baked, &bark_files, budget.bark_max_px * 2).is_none());
        assert!(baked_stack(&baked, &bark_files[1..], budget.bark_max_px).is_none());
    }
}
