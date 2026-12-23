use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::sync::Arc;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext, RenderAssetUsages};
use bevy::image::{CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor, ImageType};
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy_jayzee::shell::pace::{grant_slice, rest};
use bevy_jayzee::shell::scene_math::Unpacking;

use rig::{Corner, Palette, Rig, Skeleton};

pub mod rig;

type Failure = Box<dyn Error + Send + Sync>;

#[derive(Asset, TypePath)]
pub struct GlbScene {
    pub parts: Vec<GlbPart>,
    pub min: Vec3,
    pub max: Vec3,
    pub skin: Option<GlbSkin>,
}

#[derive(Clone)]
pub struct GlbSkin {
    pub rig: Arc<Rig>,
    pub inverse_bindposes: Handle<SkinnedMeshInverseBindposes>,
}

pub struct GlbPart {
    pub mesh: Handle<Mesh>,
    pub material: StandardMaterial,
    pub external_texture: Option<String>,
}

#[derive(Default)]
struct Surface {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
}

#[derive(Default, TypePath)]
pub struct GlbLoader;

impl AssetLoader for GlbLoader {
    type Asset = GlbScene;
    type Settings = ();
    type Error = Failure;

    async fn load(&self, reader: &mut dyn Reader, _settings: &(), load_context: &mut LoadContext<'_>) -> Result<GlbScene, Failure> {
        let mut packed = Vec::new();
        reader.read_to_end(&mut packed).await?;
        let mut unpacking = Unpacking::new(&packed)?;
        loop {
            rest().await;
            if !unpacking.step()? {
                break;
            }
        }
        build(&unpacking.out, load_context).await
    }

    fn extensions(&self) -> &[&str] {
        &["glb.zst", "glb"]
    }
}

async fn build(bytes: &[u8], load_context: &mut LoadContext<'_>) -> Result<GlbScene, Failure> {
    rest().await;
    let gltf = gltf::Gltf::from_slice(bytes)?;
    let blob = gltf.blob.as_deref().ok_or("glb has no BIN chunk")?;
    let globals = node_globals(&gltf);
    let names = names_of(bytes)?;
    let skeleton = Skeleton::read(&gltf, &names.nodes);
    let borrowed = rig::retarget(&skeleton);
    let humanoid = borrowed.is_some();
    rest().await;
    let clips = borrowed.or_else(|| rig::own_clips(&gltf, &names.animations, &skeleton, blob));
    let mut palette = Palette::default();
    let mut surfaces: BTreeMap<Option<usize>, Surface> = BTreeMap::new();
    let mut looks: BTreeMap<Option<usize>, gltf::Material> = BTreeMap::new();
    for node in gltf.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let placed = placement(&node, &globals, blob);
        let slots = if clips.is_some() { slots_of(&node, placed, &skeleton, blob, &mut palette) } else { Vec::new() };
        for primitive in mesh.primitives().filter(|p| p.mode() == gltf::mesh::Mode::Triangles) {
            rest().await;
            let material = primitive.material();
            add_primitive(&primitive, placed, blob, &slots, surfaces.entry(material.index()).or_default())?;
            looks.insert(material.index(), material);
        }
    }
    let mut min = Vec3::INFINITY;
    let mut max = Vec3::NEG_INFINITY;
    for position in surfaces.values().flat_map(|surface| &surface.positions) {
        min = min.min(Vec3::from(*position));
        max = max.max(Vec3::from(*position));
    }
    if !(min.is_finite() && max.is_finite()) {
        return Err("glb has no triangles".into());
    }
    rest().await;
    let skin = clips.filter(|_| surfaces.values().all(|surface| surface.joints.len() == surface.positions.len()) && !palette.bones.is_empty() && palette.bones.len() <= rig::MAX_JOINTS).and_then(|clips| {
        let corners: Vec<Corner> = surfaces
            .values()
            .flat_map(|surface| surface.positions.iter().zip(&surface.joints).zip(&surface.weights))
            .map(|((at, joints), weights)| Corner { at: Vec3::from(*at), joints: *joints, weights: *weights })
            .collect();
        if humanoid && !rig::walks_like_a_human(&skeleton, &palette, &corners) {
            return None;
        }
        let rig = Rig::new(skeleton, clips, &palette, &corners, min.y);
        Some(GlbSkin { rig: Arc::new(rig), inverse_bindposes: load_context.add_labeled_asset("skin".to_owned(), SkinnedMeshInverseBindposes::from(palette.inverse)) })
    });
    let mut textures = HashMap::new();
    let mut parts = Vec::with_capacity(surfaces.len());
    for (part, (key, surface)) in surfaces.into_iter().enumerate() {
        rest().await;
        let (material, external_texture) = match looks.get(&key) {
            Some(look) => material_of(look, blob, load_context, &mut textures)?,
            None => (StandardMaterial::default(), None),
        };
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, surface.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, surface.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, surface.uvs)
            .with_inserted_indices(Indices::U32(surface.indices));
        if skin.is_some() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(surface.joints));
            mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, surface.weights);
        }
        parts.push(GlbPart { mesh: load_context.add_labeled_asset(format!("part{part}"), mesh), material, external_texture });
    }
    let (min, max) = names.fit.unwrap_or((min, max));
    Ok(GlbScene { parts, min, max, skin })
}

struct Names {
    nodes: Vec<String>,
    animations: Vec<String>,
    fit: Option<(Vec3, Vec3)>,
}

fn stated_fit(json: &serde_json::Value) -> Option<(Vec3, Vec3)> {
    let corner = |key: &str| -> Option<Vec3> {
        let [x, y, z] = json["asset"]["extras"]["fit"][key].as_array()?.as_slice() else { return None };
        Some(Vec3::new(x.as_f64()? as f32, y.as_f64()? as f32, z.as_f64()? as f32))
    };
    let (min, max) = (corner("min")?, corner("max")?);
    max.cmpgt(min).all().then_some((min, max))
}

fn names_of(glb: &[u8]) -> Result<Names, Failure> {
    let length = glb.get(12..16).and_then(|at| at.try_into().ok()).map(u32::from_le_bytes).ok_or("glb has no JSON chunk")? as usize;
    let json: serde_json::Value = serde_json::from_slice(glb.get(20..20 + length).ok_or("glb JSON chunk runs past the file")?)?;
    let list = |key: &str| -> Vec<String> {
        json[key].as_array().map(|rows| rows.iter().map(|row| row["name"].as_str().unwrap_or_default().to_owned()).collect()).unwrap_or_default()
    };
    Ok(Names { nodes: list("nodes"), animations: list("animations"), fit: stated_fit(&json) })
}

fn slots_of(node: &gltf::Node, placed: Mat4, skeleton: &Skeleton, blob: &[u8], palette: &mut Palette) -> Vec<u16> {
    let unplaced = placed.inverse();
    let Some(skin) = node.skin() else { return vec![palette.slot(skeleton.bone_of_node[node.index()], unplaced)] };
    let reader = skin.reader(|buffer| (buffer.index() == 0).then_some(blob));
    let inverse: Vec<Mat4> = reader.read_inverse_bind_matrices().map(|rows| rows.map(|row| Mat4::from_cols_array_2d(&row)).collect()).unwrap_or_default();
    skin.joints()
        .enumerate()
        .map(|(at, joint)| palette.slot(skeleton.bone_of_node[joint.index()], inverse.get(at).copied().unwrap_or(Mat4::IDENTITY) * unplaced))
        .collect()
}

fn node_globals(gltf: &gltf::Gltf) -> Vec<Mat4> {
    let count = gltf.nodes().count();
    let mut parents = vec![None; count];
    let mut locals = vec![Mat4::IDENTITY; count];
    for node in gltf.nodes() {
        locals[node.index()] = Mat4::from_cols_array_2d(&node.transform().matrix());
        for child in node.children() {
            parents[child.index()] = Some(node.index());
        }
    }
    (0..count)
        .map(|at| {
            let mut global = locals[at];
            let mut above = parents[at];
            for _ in 0..count {
                let Some(parent) = above else { break };
                global = locals[parent] * global;
                above = parents[parent];
            }
            global
        })
        .collect()
}

fn placement(node: &gltf::Node, globals: &[Mat4], blob: &[u8]) -> Mat4 {
    bind_pose(node, globals, blob).unwrap_or(globals[node.index()])
}

fn gather_below(node: &gltf::Node, below: &mut BTreeSet<usize>) {
    for child in node.children() {
        if below.insert(child.index()) {
            gather_below(&child, below);
        }
    }
}

fn bind_pose(node: &gltf::Node, globals: &[Mat4], blob: &[u8]) -> Option<Mat4> {
    let skin = node.skin()?;
    let joints: Vec<gltf::Node> = skin.joints().collect();
    let mut below = BTreeSet::new();
    for joint in &joints {
        gather_below(joint, &mut below);
    }
    let root = joints.iter().position(|joint| !below.contains(&joint.index()))?;
    let reader = skin.reader(|buffer| (buffer.index() == 0).then_some(blob));
    let inverse = reader.read_inverse_bind_matrices()?.nth(root)?;
    Some(globals[joints[root].index()] * Mat4::from_cols_array_2d(&inverse))
}

fn add_primitive(primitive: &gltf::Primitive, placed: Mat4, blob: &[u8], slots: &[u16], surface: &mut Surface) -> Result<(), Failure> {
    let reader = primitive.reader(|buffer| (buffer.index() == 0).then_some(blob));
    let positions: Vec<Vec3> = reader.read_positions().ok_or("primitive has no POSITION")?.map(|p| placed.transform_point3(Vec3::from(p))).collect();
    let mut indices: Vec<u32> = match reader.read_indices() {
        Some(indices) => indices.into_u32().collect(),
        None => (0..positions.len() as u32).collect(),
    };
    if indices.iter().any(|&i| i as usize >= positions.len()) {
        return Err("primitive index past its vertices".into());
    }
    if placed.determinant() < 0.0 {
        for triangle in indices.chunks_exact_mut(3) {
            triangle.swap(1, 2);
        }
    }
    let uvs: Vec<[f32; 2]> = reader.read_tex_coords(0).map(|uvs| uvs.into_f32().collect()).unwrap_or_default();
    let uv = |vertex: usize| uvs.get(vertex).copied().unwrap_or_default();
    let joints: Vec<[u16; 4]> = reader.read_joints(0).map(|joints| joints.into_u16().collect()).unwrap_or_default();
    let weights: Vec<[f32; 4]> = reader.read_weights(0).map(|weights| weights.into_f32().collect()).unwrap_or_default();
    let bind = |vertex: usize| rig::bound(joints.get(vertex).copied().unwrap_or_default(), weights.get(vertex).copied().unwrap_or_default(), slots);
    let first = surface.positions.len() as u32;
    match reader.read_normals() {
        Some(normals) => {
            let turn = Mat3::from_mat4(placed).inverse().transpose();
            surface.normals.extend(normals.map(|n| (turn * Vec3::from(n)).normalize_or(Vec3::Y).to_array()));
            surface.uvs.extend((0..positions.len()).map(uv));
            surface.positions.extend(positions.iter().map(|p| p.to_array()));
            if !slots.is_empty() {
                let (joints, weights): (Vec<[u16; 4]>, Vec<[f32; 4]>) = (0..positions.len()).map(bind).unzip();
                surface.joints.extend(joints);
                surface.weights.extend(weights);
            }
            surface.indices.extend(indices.iter().map(|i| first + i));
        }
        None => {
            for (at, triangle) in indices.chunks_exact(3).enumerate() {
                let corners = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
                let [a, b, c] = corners.map(|i| positions[i]);
                let normal = (b - a).cross(c - a).normalize_or(Vec3::Y).to_array();
                for (corner, vertex) in corners.into_iter().enumerate() {
                    surface.positions.push(positions[vertex].to_array());
                    surface.normals.push(normal);
                    surface.uvs.push(uv(vertex));
                    if !slots.is_empty() {
                        let (joints, weights) = bind(vertex);
                        surface.joints.push(joints);
                        surface.weights.push(weights);
                    }
                    surface.indices.push(first + (at * 3 + corner) as u32);
                }
            }
        }
    }
    if surface.normals.len() != surface.positions.len() {
        return Err("primitive normals do not match its positions".into());
    }
    Ok(())
}

fn material_of(look: &gltf::Material, blob: &[u8], load_context: &mut LoadContext<'_>, textures: &mut HashMap<usize, Handle<Image>>) -> Result<(StandardMaterial, Option<String>), Failure> {
    let pbr = look.pbr_metallic_roughness();
    let [r, g, b, a] = pbr.base_color_factor();
    let mut material = StandardMaterial {
        base_color: Color::linear_rgba(r, g, b, a),
        metallic: 0.0,
        perceptual_roughness: pbr.roughness_factor(),
        double_sided: look.double_sided(),
        alpha_mode: match look.alpha_mode() {
            gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
            gltf::material::AlphaMode::Mask => AlphaMode::Mask(look.alpha_cutoff().unwrap_or(0.5)),
            gltf::material::AlphaMode::Blend => AlphaMode::Blend,
        },
        ..default()
    };
    if look.double_sided() {
        material.cull_mode = None;
    }
    let Some(info) = pbr.base_color_texture() else { return Ok((material, None)) };
    let texture = info.texture();
    match texture.source().source() {
        gltf::image::Source::Uri { uri, .. } => Ok((material, Some(uri.replace(".ktx2", ".png")))),
        gltf::image::Source::View { view, mime_type } => {
            let handle = match textures.get(&texture.index()) {
                Some(handle) => handle.clone(),
                None => {
                    let bytes = blob.get(view.offset()..view.offset() + view.length()).ok_or("texture runs past the BIN chunk")?;
                    let image = Image::from_buffer(bytes, ImageType::MimeType(mime_type), CompressedImageFormats::NONE, true, tiled(), RenderAssetUsages::RENDER_WORLD)?;
                    let handle = load_context.add_labeled_asset(format!("texture{}", texture.index()), image);
                    textures.insert(texture.index(), handle.clone());
                    handle
                }
            };
            material.base_color_texture = Some(handle);
            Ok((material, None))
        }
    }
}

fn tiled() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::linear()
    })
}

pub struct ModelPlugin;

impl Plugin for ModelPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<GlbScene>().init_asset_loader::<GlbLoader>().add_systems(First, grant_slice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_jayzee::shell::scene_math::fit;

    fn glb(json: &serde_json::Value) -> Vec<u8> {
        let text = json.to_string().into_bytes();
        let mut bytes = b"glTF".to_vec();
        for word in [2, 20 + text.len() as u32, text.len() as u32] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(b"JSON");
        bytes.extend(text);
        bytes
    }

    #[test]
    fn a_model_that_states_its_fit_is_sized_by_it_and_any_other_by_its_mesh() {
        let mesh = (Vec3::new(-0.6, 0.0, -0.1), Vec3::new(0.6, 1.2, 0.1));
        let drawn = |json: serde_json::Value| {
            let (min, max) = names_of(&glb(&json)).expect("names read").fit.unwrap_or(mesh);
            fit(min, max, 2.4).height
        };
        let stated = serde_json::json!({ "asset": { "version": "2.0", "extras": { "fit": { "min": [-0.3, 0.0, -0.1], "max": [0.3, 1.2, 0.1] } } } });
        assert!((drawn(stated) - 4.8).abs() < 1e-5);
        assert!((drawn(serde_json::json!({ "asset": { "version": "2.0" } })) - 2.4).abs() < 1e-5);
        let empty = serde_json::json!({ "asset": { "version": "2.0", "extras": { "fit": { "min": [0.0, 0.0, 0.0], "max": [0.0, 0.0, 0.0] } } } });
        assert!((drawn(empty) - 2.4).abs() < 1e-5, "a fit with no extent is ignored");
    }
}
