use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext, RenderAssetUsages};
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::collections::HashMap;

type Failure = Box<dyn std::error::Error + Send + Sync>;

#[derive(Asset, TypePath)]
pub struct GlbScene {
    pub primitives: Vec<GlbPrimitive>,
}

pub struct GlbPrimitive {
    pub mesh: Handle<Mesh>,
    pub material: GlbMaterial,
    pub transform: Transform,
}

#[derive(Clone)]
pub struct GlbMaterial {
    pub standard: StandardMaterial,
    pub external_texture: Option<String>,
}

enum BaseTexture {
    None,
    Embedded(Handle<Image>),
    External(String),
}

#[derive(Default, TypePath)]
pub struct GlbLoader;

impl AssetLoader for GlbLoader {
    type Asset = GlbScene;
    type Settings = ();
    type Error = Failure;

    async fn load(&self, reader: &mut dyn Reader, _settings: &(), load_context: &mut LoadContext<'_>) -> Result<GlbScene, Failure> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let gltf = gltf::Gltf::from_slice(&bytes)?;
        let blob = gltf.blob.clone().ok_or("glb has no BIN chunk")?;
        let scene = gltf.default_scene().or_else(|| gltf.scenes().next()).ok_or("glb has no scene")?;
        let mut primitives = Vec::new();
        let mut images = HashMap::new();
        for node in scene.nodes() {
            collect(&node, Mat4::IDENTITY, &blob, load_context, &mut images, &mut primitives)?;
        }
        Ok(GlbScene { primitives })
    }

    fn extensions(&self) -> &[&str] {
        &["glb"]
    }
}

fn collect(node: &gltf::Node, parent: Mat4, blob: &[u8], load_context: &mut LoadContext<'_>, images: &mut HashMap<usize, Handle<Image>>, out: &mut Vec<GlbPrimitive>) -> Result<(), Failure> {
    let global = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(mesh) = node.mesh() {
        for (index, primitive) in mesh.primitives().enumerate() {
            let reader = primitive.reader(|buffer| (buffer.index() == 0).then_some(blob));
            let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("primitive has no POSITION")?.collect();
            let mut built = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            if let Some(indices) = reader.read_indices() {
                built.insert_indices(Indices::U32(indices.into_u32().collect()));
            }
            match reader.read_normals() {
                Some(normals) => built.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals.collect::<Vec<[f32; 3]>>()),
                None => {
                    built.duplicate_vertices();
                    built.compute_flat_normals();
                }
            }
            if let Some(uvs) = reader.read_tex_coords(0) {
                built.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs.into_f32().collect::<Vec<[f32; 2]>>());
            }
            let material = primitive.material();
            let pbr = material.pbr_metallic_roughness();
            let base = pbr.base_color_factor();
            let (base_texture, external_texture) = match base_texture(&pbr, blob, load_context, images)? {
                BaseTexture::None => (None, None),
                BaseTexture::Embedded(handle) => (Some(handle), None),
                BaseTexture::External(path) => (None, Some(path)),
            };
            let standard = StandardMaterial {
                base_color: Color::srgba(base[0], base[1], base[2], base[3]),
                base_color_texture: base_texture,
                metallic: pbr.metallic_factor(),
                perceptual_roughness: pbr.roughness_factor(),
                double_sided: material.double_sided(),
                alpha_mode: match material.alpha_mode() {
                    gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
                    gltf::material::AlphaMode::Mask => AlphaMode::Mask(material.alpha_cutoff().unwrap_or(0.5)),
                    gltf::material::AlphaMode::Blend => AlphaMode::Blend,
                },
                ..default()
            };
            let mesh_handle = load_context.add_labeled_asset(format!("mesh{}-{index}", mesh.index()), built);
            out.push(GlbPrimitive {
                mesh: mesh_handle,
                material: GlbMaterial { standard, external_texture },
                transform: Transform::from_matrix(global),
            });
        }
    }
    for child in node.children() {
        collect(&child, global, blob, load_context, images, out)?;
    }
    Ok(())
}

fn base_texture(pbr: &gltf::material::PbrMetallicRoughness, blob: &[u8], load_context: &mut LoadContext<'_>, images: &mut HashMap<usize, Handle<Image>>) -> Result<BaseTexture, Failure> {
    let Some(info) = pbr.base_color_texture() else {
        return Ok(BaseTexture::None);
    };
    let texture = info.texture();
    match texture.source().source() {
        gltf::image::Source::Uri { uri, .. } => Ok(BaseTexture::External(uri.replace(".ktx2", ".png"))),
        gltf::image::Source::View { view, mime_type } => {
            if mime_type != "image/ktx2" {
                return Ok(BaseTexture::None);
            }
            if let Some(handle) = images.get(&texture.index()) {
                return Ok(BaseTexture::Embedded(handle.clone()));
            }
            let bytes = blob.get(view.offset()..view.offset() + view.length()).ok_or("texture view runs past the BIN chunk")?;
            let image = Image::from_buffer(bytes, ImageType::MimeType("image/ktx2"), CompressedImageFormats::NONE, true, ImageSampler::Default, RenderAssetUsages::default())?;
            let handle = load_context.add_labeled_asset(format!("texture{}", texture.index()), image);
            images.insert(texture.index(), handle.clone());
            Ok(BaseTexture::Embedded(handle))
        }
    }
}

pub struct GlbPlugin;

impl Plugin for GlbPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<GlbScene>().init_asset_loader::<GlbLoader>();
    }
}
