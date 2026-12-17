use super::atlas::{cull_packed, AtlasEnabled, HeightAtlas, InstanceTable, PackedInstances, ATLAS_LAYERS, INSTANCE_BYTES, ROW_TEXELS};
use crate::planet_veg::gpu::cull::frustum_planes;
use bevy::render::camera::ExtractedCamera;
use super::patch::{patch_indices, SIDE};
use crate::planet_material::terrain::TerrainMaterialHandle;
use bevy::asset::{uuid_handle, RenderAssetUsages, UntypedAssetId};
use bevy::core_pipeline::core_3d::{Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey};
use bevy::ecs::system::{lifetimeless::SRes, SystemParamItem};
use bevy::material::key::{ErasedMaterialPipelineKey, ErasedMeshPipelineKey};
use bevy::material::MaterialProperties;
use bevy::math::{Affine3, Affine3Ext};
use bevy::mesh::{MeshVertexBufferLayoutRef, MeshVertexBufferLayouts, PrimitiveTopology, VertexBufferLayout};
use bevy::pbr::{
    alpha_mode_pipeline_key, LightEntity, LightKeyCache, MaterialFragmentShader, MaterialPipeline, MeshFlags, MeshPipeline, MeshPipelineKey,
    MeshUniform, PreparedMaterial, PrepassFragmentShader, PrepassPipeline, PrepassPipelineSpecializer, SetMeshViewBindGroup, SetMeshViewBindingArrayBindGroup, SetPrepassEmptyMaterialBindGroup,
    SetPrepassViewBindGroup, SetPrepassViewEmptyBindGroup, PrepassVertexShader, Shadow, ShadowBatchSetKey, ShadowBinKey, ViewKeyCache, MATERIAL_BIND_GROUP_INDEX,
};
use bevy::prelude::*;
use bevy::render::erased_render_asset::ErasedRenderAssets;
use bevy::render::material_bind_groups::MaterialBindGroupAllocators;
use bevy::render::mesh::allocator::MeshSlabs;
use bevy::render::render_phase::{
    AddRenderCommand, BinnedRenderPhaseType, DrawFunctions, InputUniformIndex, PhaseItem, RenderCommand, RenderCommandResult, SetItemPipeline, TrackedRenderPass,
    ViewBinnedRenderPhases,
};
use bevy::render::render_resource::binding_types::{storage_buffer_read_only, storage_buffer_read_only_sized, texture_2d};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, Buffer, BufferDescriptor, BufferInitDescriptor, BufferUsages, CachedRenderPipelineId,
    Extent3d, IndexFormat, Origin3d, PipelineCache, RenderPipelineDescriptor, ShaderStages, SpecializedMeshPipeline, SpecializedMeshPipelineError, StorageBuffer,
    TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView,
    TextureViewDescriptor,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::sync_world::{MainEntity, RenderEntity, SyncToRenderWorld};
use bevy::render::view::ExtractedView;
use bevy::render::{Extract, MainWorld, Render, RenderApp, RenderSystems};
use bevy::shader::{Shader, ShaderDefVal};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::Arc;
use std::ops::Range;

pub const RECORDS_BINDING: u32 = 100;
pub const ROWS_BINDING: u32 = 101;
const MESH_BINDING: u32 = 0;
const ROW_BYTES: u32 = (ROW_TEXELS * 16) as u32;
const ATLAS_SHADER: Handle<Shader> = uuid_handle!("4be2a7c1-0d3f-4e86-b1a5-6c9e2f7d8a40");
const ATLAS_SHADER_PATH: &str = "shaders/planet/atlas_instanced.wgsl";
const ATLAS_SHADER_SOURCE: &str = include_str!("../../assets/shaders/planet/atlas_instanced.wgsl");

#[derive(Component)]
pub struct AtlasTerrain;

#[derive(Resource, Default)]
struct AtlasFrame {
    enabled: bool,
    material: Option<UntypedAssetId>,
    item: Option<(Entity, MainEntity)>,
    rows: Vec<(u32, Vec<[f32; 4]>)>,
    instances: Option<PackedInstances>,
    generation: Option<u64>,
}

#[derive(Resource, Default)]
struct AtlasGpu {
    rows: Option<(Texture, TextureView)>,
    records: Option<Buffer>,
    indices: Option<Buffer>,
    bind_group: Option<BindGroup>,
    levels: Vec<(u8, Range<u32>)>,
    packed: Option<PackedInstances>,
    visible: Option<Buffer>,
    bind_group_visible: Option<BindGroup>,
    levels_all: Vec<(u8, Range<u32>)>,
}

#[derive(Resource, Default)]
struct AtlasPipelines {
    material: Option<UntypedAssetId>,
    grid_layout: Option<MeshVertexBufferLayoutRef>,
    main: HashMap<MeshPipelineKey, CachedRenderPipelineId>,
    shadow: HashMap<MeshPipelineKey, (CachedRenderPipelineId, bool)>,
}

fn atlas_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "atlas_terrain_layout",
        &BindGroupLayoutEntries::with_indices(
            ShaderStages::VERTEX_FRAGMENT,
            (
                (MESH_BINDING, storage_buffer_read_only::<MeshUniform>(false)),
                (RECORDS_BINDING, storage_buffer_read_only_sized(false, None)),
                (ROWS_BINDING, texture_2d(TextureSampleType::Float { filterable: false })),
            ),
        ),
    )
}

fn identity_mesh_uniform() -> MeshUniform {
    let identity = Affine3::IDENTITY;
    let (local_from_world_transpose_a, local_from_world_transpose_b) = identity.inverse_transpose_3x3();
    let flags = MeshFlags::SHADOW_RECEIVER.bits() | MeshFlags::SIGN_DETERMINANT_MODEL_3X3.bits();
    MeshUniform {
        world_from_local: identity.to_transpose(),
        previous_world_from_local: identity.to_transpose(),
        local_from_world_transpose_a,
        local_from_world_transpose_b,
        flags,
        lightmap_uv_rect: UVec2::ZERO,
        first_vertex_index: 0,
        current_skin_index: u32::MAX,
        material_and_lightmap_bind_group_slot: u32::from(u16::MAX) << 16,
        tag: 0,
        morph_descriptor_index: u32::MAX,
        metadata_index: 0,
    }
}

fn grid_layout(layouts: &mut MeshVertexBufferLayouts) -> MeshVertexBufferLayoutRef {
    let count = SIDE * SIDE;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32; 3]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32; 2]; count])
        .get_mesh_vertex_buffer_layout(layouts)
}

fn grid_key() -> MeshPipelineKey {
    MeshPipelineKey::from_primitive_topology_and_strip_index(PrimitiveTopology::TriangleList, None)
}

fn erased_key(key: MeshPipelineKey, type_id: TypeId, properties: &MaterialProperties) -> ErasedMaterialPipelineKey {
    ErasedMaterialPipelineKey { type_id, mesh_key: ErasedMeshPipelineKey::new(key), material_key: properties.material_key.clone() }
}

fn no_vertex_buffers() -> Vec<VertexBufferLayout> {
    Vec::new()
}

fn main_descriptor(
    mesh_pipeline: &MeshPipeline,
    properties: &MaterialProperties,
    type_id: TypeId,
    key: MeshPipelineKey,
    layout: &MeshVertexBufferLayoutRef,
) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
    let mut descriptor = mesh_pipeline.specialize(key, layout)?;
    let material_group = ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), MATERIAL_BIND_GROUP_INDEX as u32);
    descriptor.vertex.shader_defs.push(material_group.clone());
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader_defs.push(material_group);
        if let Some(shader) = properties.get_shader(MaterialFragmentShader) {
            fragment.shader = shader;
        }
        if properties.bindless {
            fragment.shader_defs.push("BINDLESS".into());
        }
    }
    if let Some(material_layout) = properties.material_layout.clone() {
        descriptor.layout.insert(MATERIAL_BIND_GROUP_INDEX, material_layout);
    }
    if let Some(specialize) = properties.user_specialize {
        let pipeline = MaterialPipeline { mesh_pipeline: mesh_pipeline.clone() };
        specialize(&pipeline as &dyn Any, &mut descriptor, layout, erased_key(key, type_id, properties))?;
    }
    descriptor.label = Some("atlas_terrain_pipeline".into());
    descriptor.vertex.shader = ATLAS_SHADER;
    descriptor.vertex.entry_point = Some("vertex".into());
    descriptor.vertex.buffers = no_vertex_buffers();
    descriptor.layout[2] = atlas_layout();
    Ok(descriptor)
}

fn shadow_descriptor(
    prepass: &PrepassPipeline,
    properties: &std::sync::Arc<MaterialProperties>,
    type_id: TypeId,
    key: MeshPipelineKey,
    layout: &MeshVertexBufferLayoutRef,
) -> Result<(RenderPipelineDescriptor, bool), SpecializedMeshPipelineError> {
    let specializer = PrepassPipelineSpecializer { pipeline: prepass.clone(), properties: properties.clone() };
    let mut descriptor = specializer.specialize(erased_key(key, type_id, properties), layout)?;
    let clamped = descriptor.fragment.is_some();
    descriptor.label = Some("atlas_terrain_shadow_pipeline".into());
    descriptor.vertex.shader = ATLAS_SHADER;
    descriptor.vertex.entry_point = Some(if clamped { "shadow_vertex_clamped" } else { "shadow_vertex" }.into());
    descriptor.vertex.buffers = no_vertex_buffers();
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader = ATLAS_SHADER;
        fragment.entry_point = Some("shadow_fragment".into());
    }
    let material_bound = descriptor.layout.get(MATERIAL_BIND_GROUP_INDEX) != Some(&prepass.empty_layout);
    descriptor.layout[2] = atlas_layout();
    Ok((descriptor, material_bound))
}

fn spawn_atlas_draw(mut commands: Commands, enabled: Option<Res<AtlasEnabled>>) {
    if enabled.is_some_and(|flag| flag.0) {
        commands.spawn((AtlasTerrain, SyncToRenderWorld::default()));
    }
}

fn extract_atlas(
    mut frame: ResMut<AtlasFrame>,
    enabled: Extract<Option<Res<AtlasEnabled>>>,
    material: Extract<Option<Res<TerrainMaterialHandle>>>,
    instances: Extract<Option<Res<InstanceTable>>>,
    draws: Extract<Query<(Entity, &RenderEntity), With<AtlasTerrain>>>,
) {
    frame.enabled = enabled.as_deref().is_some_and(|flag| flag.0);
    if !frame.enabled {
        return;
    }
    frame.material = material.as_deref().map(|handle| handle.0.id().untyped());
    frame.item = draws.iter().next().map(|(main, render)| (render.id(), MainEntity::from(main)));
    if let Some(instances) = instances.as_deref() {
        if frame.generation != Some(instances.generation()) {
            frame.generation = Some(instances.generation());
            frame.instances = Some(instances.packed());
        }
    }
}

fn extract_rows(mut frame: ResMut<AtlasFrame>, mut main_world: ResMut<MainWorld>) {
    if !frame.enabled {
        return;
    }
    if let Some(mut atlas) = main_world.get_resource_mut::<HeightAtlas>() {
        let rows = atlas.take_rows();
        frame.rows.extend(rows);
    }
}

fn row_bytes(row: &[[f32; 4]]) -> Vec<u8> {
    row.iter().flatten().flat_map(|value| value.to_le_bytes()).collect()
}

fn prepare_atlas(
    mut frame: ResMut<AtlasFrame>,
    mut gpu: ResMut<AtlasGpu>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    views: Query<&ExtractedView, With<ExtractedCamera>>,
    cull_stats: Option<Res<AtlasCullStats>>,
) {
    if !frame.enabled {
        return;
    }
    if gpu.bind_group.is_none() {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("atlas_terrain_rows"),
            size: Extent3d { width: ROW_TEXELS as u32, height: ATLAS_LAYERS as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba32Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        let records = device.create_buffer(&BufferDescriptor {
            label: Some("atlas_terrain_records"),
            size: (ATLAS_LAYERS * INSTANCE_BYTES) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let index_bytes: Vec<u8> = patch_indices().iter().flat_map(|index| index.to_le_bytes()).collect();
        let indices = device.create_buffer_with_data(&BufferInitDescriptor { label: Some("atlas_terrain_grid_indices"), contents: &index_bytes, usage: BufferUsages::INDEX });
        let mut mesh = StorageBuffer::from(identity_mesh_uniform());
        mesh.write_buffer(&device, &queue);
        let Some(mesh_binding) = mesh.binding() else { return };
        let layout = pipeline_cache.get_bind_group_layout(&atlas_layout());
        let bind_group = device.create_bind_group(
            "atlas_terrain_bind_group",
            &layout,
            &BindGroupEntries::with_indices(((MESH_BINDING, mesh_binding), (RECORDS_BINDING, records.as_entire_binding()), (ROWS_BINDING, &view))),
        );
        let visible = device.create_buffer(&BufferDescriptor {
            label: Some("atlas_terrain_visible_records"),
            size: (ATLAS_LAYERS * INSTANCE_BYTES) as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let Some(visible_mesh_binding) = mesh.binding() else { return };
        let bind_group_visible = device.create_bind_group(
            "atlas_terrain_visible_bind_group",
            &layout,
            &BindGroupEntries::with_indices(((MESH_BINDING, visible_mesh_binding), (RECORDS_BINDING, visible.as_entire_binding()), (ROWS_BINDING, &view))),
        );
        *gpu = AtlasGpu {
            rows: Some((texture, view)),
            records: Some(records),
            indices: Some(indices),
            bind_group: Some(bind_group),
            levels: Vec::new(),
            packed: None,
            visible: Some(visible),
            bind_group_visible: Some(bind_group_visible),
            levels_all: Vec::new(),
        };
    }
    let AtlasGpu { rows: Some((texture, _)), records: Some(records), .. } = &*gpu else { return };
    for (layer, row) in frame.rows.drain(..) {
        if layer as usize >= ATLAS_LAYERS || row.len() != ROW_TEXELS {
            continue;
        }
        queue.write_texture(
            TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d { x: 0, y: layer, z: 0 }, aspect: TextureAspect::All },
            &row_bytes(&row),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW_BYTES), rows_per_image: None },
            Extent3d { width: ROW_TEXELS as u32, height: 1, depth_or_array_layers: 1 },
        );
    }
    if let Some(packed) = frame.instances.take() {
        let fitting = packed.bytes.len().min(ATLAS_LAYERS * INSTANCE_BYTES);
        if fitting > 0 {
            queue.write_buffer(records, 0, &packed.bytes[..fitting]);
        }
        let capacity = (fitting / INSTANCE_BYTES) as u32;
        gpu.levels_all = packed.levels.iter().cloned().map(|(level, range)| (level, range.start.min(capacity)..range.end.min(capacity))).filter(|(_, range)| !range.is_empty()).collect();
        gpu.packed = Some(packed);
    }
    let planes = views.iter().next().map(|view| {
        let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
        frustum_planes(clip_from_world)
    });
    if let Some(stats) = cull_stats.as_deref() {
        stats.has_view.store(planes.is_some(), std::sync::atomic::Ordering::SeqCst);
        stats.total.store(gpu.levels_all.iter().map(|(_, range)| range.len() as u32).sum(), std::sync::atomic::Ordering::SeqCst);
    }
    let (bytes, levels) = match (gpu.packed.as_ref(), planes) {
        (None, _) => return,
        (Some(packed), Some(planes)) => cull_packed(&packed.bytes, &gpu.levels_all, &planes),
        (Some(packed), None) => {
            let fitting = packed.bytes.len().min(ATLAS_LAYERS * INSTANCE_BYTES);
            (packed.bytes[..fitting].to_vec(), gpu.levels_all.clone())
        }
    };
    if let Some(visible) = gpu.visible.as_ref() {
        if !bytes.is_empty() {
            queue.write_buffer(visible, 0, &bytes);
        }
    }
    if let Some(stats) = cull_stats.as_deref() {
        stats.visible.store(levels.iter().map(|(_, range)| range.len() as u32).sum(), std::sync::atomic::Ordering::SeqCst);
    }
    if let Some(stats) = cull_stats.as_deref() {
        widen_range(&stats.main_levels, levels.len() as u32);
        widen_range(&stats.cascade_levels, gpu.levels_all.len() as u32);
    }
    gpu.levels = levels;
}

fn reset_on_material_change(frame: &AtlasFrame, pipelines: &mut AtlasPipelines) {
    if pipelines.material != frame.material {
        pipelines.material = frame.material;
        pipelines.main.clear();
        pipelines.shadow.clear();
    }
}

fn queue_atlas(
    frame: Res<AtlasFrame>,
    gpu: Res<AtlasGpu>,
    materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    mesh_pipeline: Res<MeshPipeline>,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<AtlasPipelines>,
    mut layouts: ResMut<MeshVertexBufferLayouts>,
    view_key_cache: Res<ViewKeyCache>,
    mut phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    draw_functions: Res<DrawFunctions<Opaque3d>>,
    views: Query<&ExtractedView>,
) {
    let (Some(item), Some(material_id)) = (frame.item, frame.material) else { return };
    let drawable = frame.enabled && gpu.bind_group.is_some() && !gpu.levels.is_empty();
    let material = materials.get(material_id);
    reset_on_material_change(&frame, &mut pipelines);
    let layout = pipelines.grid_layout.get_or_insert_with(|| grid_layout(&mut layouts)).clone();
    let draw_function = draw_functions.read().id::<DrawAtlasTerrain>();
    for view in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        phase.remove(item.1);
        let (true, Some(material), Some(view_key)) = (drawable, material, view_key_cache.get(&view.retained_view_entity)) else { continue };
        let properties = &material.properties;
        let key = *view_key | grid_key() | properties.mesh_pipeline_key_bits.downcast::<MeshPipelineKey>() | alpha_mode_pipeline_key(properties.alpha_mode, &Msaa::from_samples(view_key.msaa_samples()));
        let pipeline = match pipelines.main.get(&key) {
            Some(&pipeline) => pipeline,
            None => match main_descriptor(&mesh_pipeline, properties, material_id.type_id(), key, &layout) {
                Ok(descriptor) => *pipelines.main.entry(key).or_insert_with(|| pipeline_cache.queue_render_pipeline(descriptor)),
                Err(error) => {
                    error!("atlas terrain pipeline: {error}");
                    continue;
                }
            },
        };
        phase.add(
            Opaque3dBatchSetKey { draw_function, pipeline, material_bind_group_index: None, lightmap_slab: None, slabs: MeshSlabs::default() },
            Opaque3dBinKey { asset_id: AssetId::<Mesh>::default().untyped() },
            item,
            InputUniformIndex::default(),
            BinnedRenderPhaseType::NonMesh,
        );
    }
}

fn queue_atlas_shadows(
    frame: Res<AtlasFrame>,
    gpu: Res<AtlasGpu>,
    materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    prepass: Res<PrepassPipeline>,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<AtlasPipelines>,
    mut layouts: ResMut<MeshVertexBufferLayouts>,
    light_key_cache: Res<LightKeyCache>,
    mut phases: ResMut<ViewBinnedRenderPhases<Shadow>>,
    draw_functions: Res<DrawFunctions<Shadow>>,
    lights: Query<&ExtractedView, With<LightEntity>>,
) {
    let (Some(item), Some(material_id)) = (frame.item, frame.material) else { return };
    let material = materials.get(material_id).filter(|material| material.properties.shadows_enabled);
    let drawable = frame.enabled && gpu.bind_group.is_some() && !gpu.levels_all.is_empty();
    reset_on_material_change(&frame, &mut pipelines);
    let layout = pipelines.grid_layout.get_or_insert_with(|| grid_layout(&mut layouts)).clone();
    let (depth_only, with_material) = {
        let functions = draw_functions.read();
        (functions.id::<DrawAtlasShadow>(), functions.id::<DrawAtlasShadowWithMaterial>())
    };
    for view in &lights {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        phase.remove(item.1);
        let (true, Some(material), Some(light_key)) = (drawable, material, light_key_cache.get(&view.retained_view_entity)) else { continue };
        let properties = &material.properties;
        let mut key = *light_key | grid_key();
        if properties.get_shader(PrepassVertexShader).is_some() || properties.get_shader(PrepassFragmentShader).is_some() {
            key |= MeshPipelineKey::PREPASS_READS_MATERIAL;
        }
        let (pipeline, material_bound) = match pipelines.shadow.get(&key) {
            Some(&cached) => cached,
            None => match shadow_descriptor(&prepass, properties, material_id.type_id(), key, &layout) {
                Ok((descriptor, material_bound)) => *pipelines.shadow.entry(key).or_insert_with(|| (pipeline_cache.queue_render_pipeline(descriptor), material_bound)),
                Err(error) => {
                    error!("atlas terrain shadow pipeline: {error}");
                    continue;
                }
            },
        };
        phase.add(
            ShadowBatchSetKey { pipeline, draw_function: if material_bound { with_material } else { depth_only }, material_bind_group_index: None, slabs: MeshSlabs::default() },
            ShadowBinKey { asset_id: AssetId::<Mesh>::default().untyped() },
            item,
            InputUniformIndex::default(),
            BinnedRenderPhaseType::NonMesh,
        );
    }
}

struct SetAtlasBindGroup<const I: usize>;

impl<P: PhaseItem, const I: usize> RenderCommand<P> for SetAtlasBindGroup<I> {
    type Param = SRes<AtlasGpu>;
    type ViewQuery = ();
    type ItemQuery = ();

    fn render<'w>(_item: &P, _view: (), _entity: Option<()>, gpu: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        let Some(bind_group) = gpu.into_inner().bind_group.as_ref() else { return RenderCommandResult::Skip };
        pass.set_bind_group(I, bind_group, &[]);
        RenderCommandResult::Success
    }
}

struct SetTerrainMaterialBindGroup<const I: usize>;

impl<P: PhaseItem, const I: usize> RenderCommand<P> for SetTerrainMaterialBindGroup<I> {
    type Param = (SRes<AtlasFrame>, SRes<ErasedRenderAssets<PreparedMaterial>>, SRes<MaterialBindGroupAllocators>);
    type ViewQuery = ();
    type ItemQuery = ();

    fn render<'w>(
        _item: &P,
        _view: (),
        _entity: Option<()>,
        (frame, materials, allocators): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let (frame, materials, allocators) = (frame.into_inner(), materials.into_inner(), allocators.into_inner());
        let Some(material_id) = frame.material else { return RenderCommandResult::Skip };
        let Some(material) = materials.get(material_id) else { return RenderCommandResult::Skip };
        let Some(allocator) = allocators.get(&material_id.type_id()) else { return RenderCommandResult::Skip };
        let Some(slab) = allocator.get(material.binding.group) else { return RenderCommandResult::Skip };
        let Some(bind_group) = slab.bind_group() else { return RenderCommandResult::Skip };
        pass.set_bind_group(I, bind_group, &[]);
        RenderCommandResult::Success
    }
}

struct DrawAtlasLevels;

impl<P: PhaseItem> RenderCommand<P> for DrawAtlasLevels {
    type Param = SRes<AtlasGpu>;
    type ViewQuery = ();
    type ItemQuery = ();

    fn render<'w>(_item: &P, _view: (), _entity: Option<()>, gpu: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        let gpu = gpu.into_inner();
        let Some(indices) = gpu.indices.as_ref() else { return RenderCommandResult::Skip };
        let index_count = patch_indices().len() as u32;
        pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
        for (_, instances) in &gpu.levels {
            pass.draw_indexed(0..index_count, 0, instances.clone());
        }
        RenderCommandResult::Success
    }
}

struct DrawAtlasLevelsAll;

impl<P: PhaseItem> RenderCommand<P> for DrawAtlasLevelsAll {
    type Param = SRes<AtlasGpu>;
    type ViewQuery = ();
    type ItemQuery = ();

    fn render<'w>(_item: &P, _view: (), _entity: Option<()>, gpu: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        let gpu = gpu.into_inner();
        let Some(indices) = gpu.indices.as_ref() else { return RenderCommandResult::Skip };
        let index_count = patch_indices().len() as u32;
        pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
        for (_, instances) in &gpu.levels_all {
            pass.draw_indexed(0..index_count, 0, instances.clone());
        }
        RenderCommandResult::Success
    }
}
struct SetAtlasVisibleBindGroup<const I: usize>;

impl<P: PhaseItem, const I: usize> RenderCommand<P> for SetAtlasVisibleBindGroup<I> {
    type Param = SRes<AtlasGpu>;
    type ViewQuery = ();
    type ItemQuery = ();

    fn render<'w>(_item: &P, _view: (), _entity: Option<()>, gpu: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        let Some(bind_group) = gpu.into_inner().bind_group_visible.as_ref() else { return RenderCommandResult::Skip };
        pass.set_bind_group(I, bind_group, &[]);
        RenderCommandResult::Success
    }
}


type DrawAtlasTerrain = (
    SetItemPipeline,
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    SetAtlasVisibleBindGroup<2>,
    SetTerrainMaterialBindGroup<{ MATERIAL_BIND_GROUP_INDEX }>,
    DrawAtlasLevels,
);

type DrawAtlasShadow = (
    SetItemPipeline,
    SetPrepassViewBindGroup<0>,
    SetPrepassViewEmptyBindGroup<1>,
    SetAtlasBindGroup<2>,
    SetPrepassEmptyMaterialBindGroup<{ MATERIAL_BIND_GROUP_INDEX }>,
    DrawAtlasLevelsAll,
);

type DrawAtlasShadowWithMaterial = (
    SetItemPipeline,
    SetPrepassViewBindGroup<0>,
    SetPrepassViewEmptyBindGroup<1>,
    SetAtlasBindGroup<2>,
    SetTerrainMaterialBindGroup<{ MATERIAL_BIND_GROUP_INDEX }>,
    DrawAtlasLevelsAll,
);

pub struct AtlasRenderPlugin;

#[derive(Resource, Clone, Default)]
pub struct AtlasCullStats {
    pub has_view: Arc<AtomicBool>,
    pub total: Arc<AtomicU32>,
    pub visible: Arc<AtomicU32>,
    pub main_levels: Arc<std::sync::Mutex<Option<(u32, u32)>>>,
    pub cascade_levels: Arc<std::sync::Mutex<Option<(u32, u32)>>>,
    pub grid_indices: Arc<AtomicU32>,
}

pub fn widen_range(range: &std::sync::Mutex<Option<(u32, u32)>>, value: u32) {
    if let Ok(mut range) = range.lock() {
        *range = Some(match *range {
            Some((lo, hi)) => (lo.min(value), hi.max(value)),
            None => (value, value),
        });
    }
}

pub fn take_range(range: &std::sync::Mutex<Option<(u32, u32)>>) -> Option<(u32, u32)> {
    range.lock().ok().and_then(|mut range| range.take())
}

impl Plugin for AtlasRenderPlugin {
    fn build(&self, app: &mut App) {
        let cull_stats = AtlasCullStats::default();
        cull_stats.grid_indices.store(patch_indices().len() as u32, std::sync::atomic::Ordering::SeqCst);
        app.insert_resource(cull_stats.clone());
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(ATLAS_SHADER.id(), Shader::from_wgsl(ATLAS_SHADER_SOURCE, ATLAS_SHADER_PATH));
        }
        app.add_systems(Startup, spawn_atlas_draw);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .insert_resource(cull_stats)
            .init_resource::<AtlasFrame>()
            .init_resource::<AtlasGpu>()
            .init_resource::<AtlasPipelines>()
            .add_render_command::<Opaque3d, DrawAtlasTerrain>()
            .add_render_command::<Shadow, DrawAtlasShadow>()
            .add_render_command::<Shadow, DrawAtlasShadowWithMaterial>()
            .add_systems(ExtractSchedule, (extract_atlas, extract_rows).chain())
            .add_systems(Render, ((queue_atlas, queue_atlas_shadows).chain().in_set(RenderSystems::QueueMeshes), prepare_atlas.in_set(RenderSystems::PrepareResources)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identity_mesh_entry_carries_no_lod_index_bits() {
        let flags = identity_mesh_uniform().flags;
        assert_eq!(flags & MeshFlags::LOD_INDEX_MASK.bits(), 0, "mesh[0] must read LOD index 0, not the mask");
        assert_ne!(flags & MeshFlags::SHADOW_RECEIVER.bits(), 0);
    }
}
