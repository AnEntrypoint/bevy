use super::gpu::{DRAW_SHADER, SHADOW_SHADER, SoftImages};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

pub const DRAW_ENTRIES: [&str; 6] = ["soft_vertex", "cloth_fragment", "jelly_fragment", "afloat_fragment", "soft_shadow_vertex", "cloth_shadow_fragment"];

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ClothMaterial {
    #[texture(0, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub params: Handle<Image>,
    #[texture(1, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub pose: Handle<Image>,
    #[storage(2, read_only, visibility(fragment))]
    pub air: Handle<ShaderBuffer>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct JellyMaterial {
    #[texture(0, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub params: Handle<Image>,
    #[texture(1, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub pose: Handle<Image>,
    #[storage(2, read_only, visibility(fragment))]
    pub air: Handle<ShaderBuffer>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct AfloatMaterial {
    #[texture(0, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub params: Handle<Image>,
    #[texture(1, sample_type = "float", filterable = false, visibility(vertex, fragment))]
    pub pose: Handle<Image>,
    #[storage(2, read_only, visibility(fragment))]
    pub air: Handle<ShaderBuffer>,
}

impl ClothMaterial {
    pub fn of(images: &SoftImages) -> ClothMaterial {
        ClothMaterial { params: images.params.clone(), pose: images.pose.clone(), air: images.air.clone() }
    }
}

impl JellyMaterial {
    pub fn of(images: &SoftImages) -> JellyMaterial {
        JellyMaterial { params: images.params.clone(), pose: images.pose.clone(), air: images.air.clone() }
    }
}

impl AfloatMaterial {
    pub fn of(images: &SoftImages) -> AfloatMaterial {
        AfloatMaterial { params: images.params.clone(), pose: images.pose.clone(), air: images.air.clone() }
    }
}

fn entered(descriptor: &mut RenderPipelineDescriptor, vertex: &'static str, fragment: &'static str) {
    descriptor.primitive.cull_mode = None;
    descriptor.vertex.entry_point = Some(vertex.into());
    descriptor.vertex.shader_defs.clear();
    if let Some(stage) = descriptor.fragment.as_mut() {
        stage.shader_defs.clear();
        stage.entry_point = Some(fragment.into());
    }
}

impl Material for ClothMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(DRAW_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(DRAW_SHADER)
    }

    fn prepass_vertex_shader() -> ShaderRef {
        ShaderRef::Handle(SHADOW_SHADER)
    }

    fn prepass_fragment_shader() -> ShaderRef {
        ShaderRef::Handle(SHADOW_SHADER)
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }

    fn enable_prepass() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if descriptor.vertex.shader == SHADOW_SHADER {
            entered(descriptor, DRAW_ENTRIES[4], DRAW_ENTRIES[5]);
        } else {
            entered(descriptor, DRAW_ENTRIES[0], DRAW_ENTRIES[1]);
        }
        Ok(())
    }
}

impl Material for JellyMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(DRAW_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(DRAW_SHADER)
    }

    fn reads_view_transmission_texture(&self) -> bool {
        true
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        entered(descriptor, DRAW_ENTRIES[0], DRAW_ENTRIES[2]);
        Ok(())
    }
}

impl Material for AfloatMaterial {
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Handle(DRAW_SHADER)
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(DRAW_SHADER)
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        entered(descriptor, DRAW_ENTRIES[0], DRAW_ENTRIES[3]);
        Ok(())
    }
}

pub fn slot_mesh(slot: usize, side: usize, wraps: bool) -> Mesh {
    let columns = if wraps { side + 1 } else { side };
    let positions: Vec<[f32; 3]> = (0..side).flat_map(|row| (0..columns).map(move |column| [column as f32, row as f32, slot as f32])).collect();
    let mut indices: Vec<u16> = Vec::with_capacity((columns - 1) * (side - 1) * 6);
    for row in 0..side - 1 {
        for column in 0..columns - 1 {
            let a = row * columns + column;
            let (b, c, d) = (a + 1, a + columns, a + columns + 1);
            let quad = if (row + column) % 2 == 0 { [a, c, d, a, d, b] } else { [a, c, b, b, c, d] };
            indices.extend(quad.map(|corner| corner as u16));
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions).with_inserted_indices(Indices::U16(indices))
}

pub fn build(app: &mut App) {
    app.add_plugins((MaterialPlugin::<ClothMaterial>::default(), MaterialPlugin::<JellyMaterial>::default(), MaterialPlugin::<AfloatMaterial>::default()));
}
