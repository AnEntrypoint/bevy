use super::atlas::{PlacedRecords, AtlasEnabled, EpochShifts, HeightAtlas, InstanceRecord, InstanceTable, LevelOrder, Row, ATLAS_LAYERS, EPOCH_WORDS, RECORD_WORDS, ROW_TEXELS, VISIBLE_BASE_WORDS};
use crate::planet_veg::gpu::cull::frustum_planes;
use bevy::render::camera::ExtractedCamera;
use super::patch::{patch_indices, PATCH_INDICES, SIDE};
use crate::planet_material::terrain::{TerrainFrameTerms, TerrainMaterialHandle};
use crate::planet_sky::air::{self, AIR_BYTES, AirBuffer, PlanetAirPlugin};
use bevy::asset::{uuid_handle, RenderAssetUsages, UntypedAssetId};
use bevy::core_pipeline::core_3d::{Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey};
use bevy::ecs::system::{lifetimeless::{Read, SRes}, SystemParamItem};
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
use bevy::render::render_resource::binding_types::{storage_buffer_read_only, storage_buffer_read_only_sized, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::{
    BindGroup, BindGroupEntries, BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindGroupLayoutEntry, Buffer, BufferDescriptor, BufferInitDescriptor, BufferUsages, CachedRenderPipelineId,
    Extent3d, IndexFormat, Origin3d, PipelineCache, RenderPipelineDescriptor, ShaderStages, SpecializedMeshPipeline, SpecializedMeshPipelineError, StorageBuffer,
    TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView,
    TextureViewDescriptor,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::sync_world::{MainEntity, RenderEntity, SyncToRenderWorld};
use bevy::render::view::{ExtractedView, RetainedViewEntity};
use bevy::render::{Extract, MainWorld, Render, RenderApp, RenderSystems};
use bevy::shader::{Shader, ShaderDefVal};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::Arc;
use std::ops::Range;

pub const RECORDS_BINDING: u32 = 100;
pub const ROWS_BINDING: u32 = 101;
pub const FRAME_BINDING: u32 = 102;
pub const AIR_BINDING: u32 = 103;
pub const ATLAS_FRAME_DEF: &str = "ATLAS_FRAME";
const FRAME_TERMS_BYTES: u64 = 48;
const MESH_BINDING: u32 = 0;
const ROW_BYTES: u32 = (ROW_TEXELS * 16) as u32;
const ATLAS_SHADER: Handle<Shader> = uuid_handle!("4be2a7c1-0d3f-4e86-b1a5-6c9e2f7d8a40");
const ATLAS_SHADER_PATH: &str = "shaders/planet/atlas_instanced.wgsl";
const ATLAS_SHADER_SOURCE: &str = include_str!("../../../../assets/shaders/planet/atlas_instanced.wgsl");

#[derive(Component)]
pub struct AtlasTerrain;

#[derive(Resource, Default)]
struct AtlasFrame {
    enabled: bool,
    material: Option<UntypedAssetId>,
    item: Option<(Entity, MainEntity)>,
    rows: Vec<(u32, Row)>,
    records: Vec<InstanceRecord>,
    order: LevelOrder,
    shifts: EpochShifts,
    dirty_records: Vec<u32>,
    shifts_dirty: bool,
    terms: Option<TerrainFrameTerms>,
    morph_clock: f32,
}

#[derive(Resource, Default)]
struct AtlasGpu {
    rows: Option<(Texture, TextureView)>,
    mesh: Option<StorageBuffer<MeshUniform>>,
    indices: Option<Buffer>,
    terms: Option<Buffer>,
    uploaded_terms: Option<(TerrainFrameTerms, f32)>,
    words: Option<Buffer>,
    visible_capacity: usize,
    bind_group: Option<BindGroup>,
    visible: Vec<u32>,
    uploaded_visible: Vec<u32>,
    placed: PlacedRecords,
    joined_rows: Vec<[f32; 4]>,
    ranges: HashMap<RetainedViewEntity, Range<u32>>,
}

const VIEW_SLOTS_AT_START: usize = 5;
const NEAR_PLANE: usize = 5;

fn view_planes(view: &ExtractedView) -> [Vec4; 6] {
    let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    frustum_planes(clip_from_world)
}

pub fn caster_planes(mut planes: [Vec4; 6]) -> [Vec4; 6] {
    planes[NEAR_PLANE] = Vec4::ZERO;
    planes
}

pub struct ViewCull {
    pub range: Range<u32>,
    pub levels: u32,
}

pub fn cull_views(placed: &mut PlacedRecords, records: &[InstanceRecord], order: &[(u8, Vec<u32>)], shifts: &EpochShifts, views: &[[Vec4; 6]], visible: &mut Vec<u32>) -> Vec<ViewCull> {
    visible.clear();
    placed.place(records, order, shifts);
    views
        .iter()
        .map(|planes| {
            let start = visible.len() as u32;
            let levels = placed.select_visible(planes, visible);
            ViewCull { range: start..visible.len() as u32, levels }
        })
        .collect()
}

pub fn record_runs(dirty: &mut Vec<u32>) -> Vec<Range<u32>> {
    dirty.sort_unstable();
    dirty.dedup();
    let mut runs: Vec<Range<u32>> = Vec::new();
    for &slot in dirty.iter() {
        match runs.last_mut() {
            Some(run) if run.end == slot => run.end += 1,
            _ => runs.push(slot..slot + 1),
        }
    }
    dirty.clear();
    runs
}

#[derive(Resource, Default)]
struct AtlasPipelines {
    material: Option<UntypedAssetId>,
    grid_layout: Option<MeshVertexBufferLayoutRef>,
    main: HashMap<MeshPipelineKey, CachedRenderPipelineId>,
    shadow: HashMap<MeshPipelineKey, (CachedRenderPipelineId, bool)>,
}

pub fn atlas_text(living: bool) -> String {
    let source = air::variant(ATLAS_SHADER_SOURCE, living);
    if living { [air::source(2, AIR_BINDING), source].concat() } else { source }
}

fn atlas_layout_entries(living: bool) -> Vec<BindGroupLayoutEntry> {
    let mut entries = BindGroupLayoutEntries::with_indices(
        ShaderStages::VERTEX_FRAGMENT,
        (
            (MESH_BINDING, storage_buffer_read_only::<MeshUniform>(false)),
            (RECORDS_BINDING, storage_buffer_read_only_sized(false, None)),
            (ROWS_BINDING, texture_2d(TextureSampleType::Float { filterable: false })),
            (FRAME_BINDING, uniform_buffer_sized(false, std::num::NonZeroU64::new(FRAME_TERMS_BYTES))),
        ),
    )
    .to_vec();
    if living {
        entries.push(uniform_buffer_sized(false, std::num::NonZeroU64::new(AIR_BYTES as u64)).build(AIR_BINDING, ShaderStages::VERTEX_FRAGMENT));
    }
    entries
}

fn atlas_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new("atlas_terrain_layout", &atlas_layout_entries(air::enabled()))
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
        fragment.shader_defs.push(ATLAS_FRAME_DEF.into());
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
    terms: Extract<Option<Res<TerrainFrameTerms>>>,
    draws: Extract<Query<(Entity, &RenderEntity), With<AtlasTerrain>>>,
) {
    frame.enabled = enabled.as_deref().is_some_and(|flag| flag.0);
    if !frame.enabled {
        return;
    }
    frame.material = material.as_deref().map(|handle| handle.0.id().untyped());
    frame.item = draws.iter().next().map(|(main, render)| (render.id(), MainEntity::from(main)));
    frame.terms = terms.as_deref().copied();
}

fn extract_main(mut frame: ResMut<AtlasFrame>, mut main_world: ResMut<MainWorld>) {
    if !frame.enabled {
        return;
    }
    if let Some(mut atlas) = main_world.get_resource_mut::<HeightAtlas>() {
        let rows = atlas.take_rows();
        frame.rows.extend(rows);
    }
    let Some(mut table) = main_world.get_resource_mut::<InstanceTable>() else { return };
    let changes = table.take_changes();
    let frame = &mut *frame;
    frame.morph_clock = table.morph_clock();
    if frame.records.is_empty() {
        frame.records = vec![InstanceRecord::default(); ATLAS_LAYERS];
    }
    for (slot, record) in changes.records {
        frame.records[slot as usize] = record;
        frame.dirty_records.push(slot);
    }
    if let Some(order) = changes.order {
        frame.order = order;
    }
    if let Some(shifts) = changes.shifts {
        frame.shifts = shifts;
        frame.shifts_dirty = true;
    }
}

fn upload_rows(queue: &RenderQueue, texture: &Texture, rows: &mut Vec<(u32, Row)>, joined: &mut Vec<[f32; 4]>) {
    rows.retain(|(layer, row)| (*layer as usize) < ATLAS_LAYERS && row.len() == ROW_TEXELS);
    rows.sort_by_key(|(layer, _)| *layer);
    let mut start = 0;
    while start < rows.len() {
        let mut end = start + 1;
        while end < rows.len() && rows[end].0 == rows[end - 1].0 + 1 {
            end += 1;
        }
        let texels: &[[f32; 4]] = if end - start == 1 {
            &rows[start].1
        } else {
            joined.clear();
            for (_, row) in &rows[start..end] {
                joined.extend_from_slice(row);
            }
            &joined[..]
        };
        queue.write_texture(
            TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d { x: 0, y: rows[start].0, z: 0 }, aspect: TextureAspect::All },
            bytemuck::cast_slice(texels),
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW_BYTES), rows_per_image: None },
            Extent3d { width: ROW_TEXELS as u32, height: (end - start) as u32, depth_or_array_layers: 1 },
        );
        start = end;
    }
    rows.clear();
}

fn terms_words(terms: &TerrainFrameTerms, morph_clock: f32) -> [f32; 12] {
    let [c, t, s] = [terms.planet_center, terms.tex_cam_frac, terms.sun_dir];
    [c.x, c.y, c.z, f32::from_bits(terms.skip), t.x, t.y, t.z, morph_clock, s.x, s.y, s.z, 0.0]
}

const WORD_BYTES: u64 = 4;

fn prepare_atlas(
    mut frame: ResMut<AtlasFrame>,
    mut gpu: ResMut<AtlasGpu>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    cameras: Query<&ExtractedView, With<ExtractedCamera>>,
    lights: Query<&ExtractedView, With<LightEntity>>,
    cull_stats: Option<Res<AtlasCullStats>>,
    felt: Option<Res<AirBuffer>>,
) {
    if !frame.enabled {
        return;
    }
    let (frame, gpu) = (&mut *frame, &mut *gpu);
    if gpu.rows.is_none() {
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
        let indices = device.create_buffer_with_data(&BufferInitDescriptor { label: Some("atlas_terrain_grid_indices"), contents: bytemuck::cast_slice(&patch_indices()), usage: BufferUsages::INDEX });
        let terms = device.create_buffer(&BufferDescriptor { label: Some("atlas_terrain_frame_terms"), size: FRAME_TERMS_BYTES, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut mesh = StorageBuffer::from(identity_mesh_uniform());
        mesh.write_buffer(&device, &queue);
        *gpu = AtlasGpu { rows: Some((texture, view)), mesh: Some(mesh), indices: Some(indices), terms: Some(terms), ..default() };
    }
    if let Some((texture, _)) = gpu.rows.as_ref() {
        upload_rows(&queue, texture, &mut frame.rows, &mut gpu.joined_rows);
    }
    if let (Some(buffer), Some(terms)) = (gpu.terms.as_ref(), frame.terms) {
        if gpu.uploaded_terms != Some((terms, frame.morph_clock)) {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&terms_words(&terms, frame.morph_clock)));
            gpu.uploaded_terms = Some((terms, frame.morph_clock));
        }
    }
    let total: u32 = frame.order.iter().map(|(_, slots)| slots.len() as u32).sum();
    if let Some(stats) = cull_stats.as_deref() {
        stats.has_view.store(!cameras.is_empty(), std::sync::atomic::Ordering::SeqCst);
        stats.total.store(total, std::sync::atomic::Ordering::SeqCst);
    }
    if frame.records.is_empty() {
        return;
    }
    let camera_count = cameras.iter().count();
    let keys: Vec<RetainedViewEntity> = cameras.iter().chain(lights.iter()).map(|view| view.retained_view_entity).collect();
    let planes: Vec<[Vec4; 6]> = cameras.iter().map(view_planes).chain(lights.iter().map(|view| caster_planes(view_planes(view)))).collect();
    let culls = cull_views(&mut gpu.placed, &frame.records, &frame.order, &frame.shifts, &planes, &mut gpu.visible);
    if let Some(stats) = cull_stats.as_deref() {
        let main = culls.first().filter(|_| camera_count > 0);
        stats.visible.store(main.map_or(total, |cull| cull.range.len() as u32), std::sync::atomic::Ordering::SeqCst);
        widen_range(&stats.main_levels, main.map_or(frame.order.len() as u32, |cull| cull.levels));
        widen_range(&stats.cascade_levels, frame.order.len() as u32);
        for (index, cull) in culls.iter().enumerate() {
            let (draws, visible) = if index < camera_count { (&stats.main_draws, None) } else { (&stats.cascade_draws, Some(&stats.cascade_visible)) };
            widen_range(draws, u32::from(!cull.range.is_empty()));
            if let Some(visible) = visible {
                widen_range(visible, cull.range.len() as u32);
            }
        }
    }
    let needed = gpu.visible.len().max(VIEW_SLOTS_AT_START * ATLAS_LAYERS);
    if gpu.words.is_none() || gpu.visible_capacity < needed {
        let felt = felt.as_deref().filter(|_| air::enabled());
        if air::enabled() && felt.is_none() {
            return;
        }
        let capacity = needed.next_power_of_two();
        let size = ((VISIBLE_BASE_WORDS + capacity) as u64) * WORD_BYTES;
        let words = device.create_buffer(&BufferDescriptor { label: Some("atlas_terrain_records"), size, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false });
        let (Some((_, rows)), Some(mesh_binding), Some(terms)) = (gpu.rows.as_ref(), gpu.mesh.as_ref().and_then(|mesh| mesh.binding()), gpu.terms.as_ref()) else { return };
        let layout = pipeline_cache.get_bind_group_layout(&atlas_layout());
        let mut entries =
            BindGroupEntries::with_indices(((MESH_BINDING, mesh_binding), (RECORDS_BINDING, words.as_entire_binding()), (ROWS_BINDING, rows), (FRAME_BINDING, terms.as_entire_binding()))).to_vec();
        entries.extend(felt.map(|felt| BindGroupEntry { binding: AIR_BINDING, resource: felt.0.as_entire_binding() }));
        let bind_group = device.create_bind_group("atlas_terrain_bind_group", &layout, &entries);
        gpu.bind_group = Some(bind_group);
        gpu.words = Some(words);
        gpu.visible_capacity = capacity;
        frame.shifts_dirty = true;
        frame.dirty_records = (0..ATLAS_LAYERS as u32).collect();
        gpu.uploaded_visible.clear();
        gpu.uploaded_visible.push(u32::MAX);
    }
    let Some(words) = gpu.words.as_ref() else { return };
    if std::mem::take(&mut frame.shifts_dirty) {
        queue.write_buffer(words, 0, bytemuck::cast_slice(&frame.shifts.0));
    }
    for run in record_runs(&mut frame.dirty_records) {
        let offset = (EPOCH_WORDS + run.start as usize * RECORD_WORDS) as u64 * WORD_BYTES;
        queue.write_buffer(words, offset, bytemuck::cast_slice(&frame.records[run.start as usize..run.end as usize]));
    }
    if gpu.visible != gpu.uploaded_visible {
        if !gpu.visible.is_empty() {
            queue.write_buffer(words, VISIBLE_BASE_WORDS as u64 * WORD_BYTES, bytemuck::cast_slice(&gpu.visible));
        }
        std::mem::swap(&mut gpu.visible, &mut gpu.uploaded_visible);
    }
    gpu.ranges.clear();
    gpu.ranges.extend(keys.into_iter().zip(culls.into_iter().map(|cull| cull.range)));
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
    let drawable = frame.enabled && gpu.bind_group.is_some() && !frame.order.is_empty();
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
    let drawable = frame.enabled && gpu.bind_group.is_some() && !frame.order.is_empty();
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

struct DrawAtlasView;

impl<P: PhaseItem> RenderCommand<P> for DrawAtlasView {
    type Param = SRes<AtlasGpu>;
    type ViewQuery = Read<ExtractedView>;
    type ItemQuery = ();

    fn render<'w>(_item: &P, view: &'w ExtractedView, _entity: Option<()>, gpu: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        let gpu = gpu.into_inner();
        let Some(indices) = gpu.indices.as_ref() else { return RenderCommandResult::Skip };
        let Some(instances) = gpu.ranges.get(&view.retained_view_entity).filter(|range| !range.is_empty()) else { return RenderCommandResult::Success };
        pass.set_index_buffer(indices.slice(..), IndexFormat::Uint32);
        pass.draw_indexed(0..PATCH_INDICES as u32, 0, instances.clone());
        RenderCommandResult::Success
    }
}

#[derive(Resource, Default)]
pub struct TerrainDrawn(AtomicBool);

impl TerrainDrawn {
    pub fn take(&self) -> bool {
        self.0.swap(false, std::sync::atomic::Ordering::Relaxed)
    }
}

struct NoteTerrainDrawn;

impl<P: PhaseItem> RenderCommand<P> for NoteTerrainDrawn {
    type Param = SRes<TerrainDrawn>;
    type ViewQuery = ();
    type ItemQuery = ();

    fn render<'w>(_item: &P, _view: (), _entity: Option<()>, drawn: SystemParamItem<'w, '_, Self::Param>, _pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        drawn.0.store(true, std::sync::atomic::Ordering::Relaxed);
        RenderCommandResult::Success
    }
}

type DrawAtlasTerrain = (
    SetItemPipeline,
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    SetAtlasBindGroup<2>,
    SetTerrainMaterialBindGroup<{ MATERIAL_BIND_GROUP_INDEX }>,
    DrawAtlasView,
    NoteTerrainDrawn,
);

type DrawAtlasShadow = (
    SetItemPipeline,
    SetPrepassViewBindGroup<0>,
    SetPrepassViewEmptyBindGroup<1>,
    SetAtlasBindGroup<2>,
    SetPrepassEmptyMaterialBindGroup<{ MATERIAL_BIND_GROUP_INDEX }>,
    DrawAtlasView,
);

type DrawAtlasShadowWithMaterial = (
    SetItemPipeline,
    SetPrepassViewBindGroup<0>,
    SetPrepassViewEmptyBindGroup<1>,
    SetAtlasBindGroup<2>,
    SetTerrainMaterialBindGroup<{ MATERIAL_BIND_GROUP_INDEX }>,
    DrawAtlasView,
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
    pub main_draws: Arc<std::sync::Mutex<Option<(u32, u32)>>>,
    pub cascade_draws: Arc<std::sync::Mutex<Option<(u32, u32)>>>,
    pub cascade_visible: Arc<std::sync::Mutex<Option<(u32, u32)>>>,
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
        if air::enabled() {
            PlanetAirPlugin::ensure(app);
        }
        let cull_stats = AtlasCullStats::default();
        cull_stats.grid_indices.store(PATCH_INDICES as u32, std::sync::atomic::Ordering::SeqCst);
        app.insert_resource(cull_stats.clone());
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(ATLAS_SHADER.id(), Shader::from_wgsl(atlas_text(air::enabled()), ATLAS_SHADER_PATH));
        }
        app.add_systems(Startup, spawn_atlas_draw);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .insert_resource(cull_stats)
            .init_resource::<AtlasFrame>()
            .init_resource::<AtlasGpu>()
            .init_resource::<TerrainDrawn>()
            .init_resource::<AtlasPipelines>()
            .add_render_command::<Opaque3d, DrawAtlasTerrain>()
            .add_render_command::<Shadow, DrawAtlasShadow>()
            .add_render_command::<Shadow, DrawAtlasShadowWithMaterial>()
            .add_systems(ExtractSchedule, (extract_atlas, extract_main).chain())
            .add_systems(Render, ((queue_atlas, queue_atlas_shadows).chain().in_set(RenderSystems::QueueMeshes), prepare_atlas.in_set(RenderSystems::PrepareResources)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(origins: &[[f32; 3]]) -> Vec<InstanceRecord> {
        origins.iter().enumerate().map(|(slot, origin)| InstanceRecord { origin: *origin, layer: slot as u32, epoch_face_level: 12, ..Default::default() }).collect()
    }

    fn cascade_clip_from_world(diameter: f32, depth: f32) -> Mat4 {
        Mat4::from_cols(Vec4::new(2.0 / diameter, 0.0, 0.0, 0.0), Vec4::new(0.0, 2.0 / diameter, 0.0, 0.0), Vec4::new(0.0, 0.0, 1.0 / depth, 0.0), Vec4::new(0.0, 0.0, 1.0, 1.0))
    }

    #[test]
    fn every_view_draws_its_culled_slots_as_one_contiguous_range_finest_level_first() {
        let records = records(&[[0.0, 0.0, -20_000.0], [0.0, 0.0, 30_000.0], [200_000.0, 0.0, -20_000.0], [1_000.0, 0.0, -30_000.0], [0.0, 0.0, -300_000.0]]);
        let order = vec![(12, vec![0, 1, 2]), (13, vec![3, 4])];
        let planes = frustum_planes(cascade_clip_from_world(100_000.0, 100_000.0));
        let mut visible = Vec::new();
        let culls = cull_views(&mut PlacedRecords::default(), &records, &order, &EpochShifts::default(), &[planes, caster_planes(planes)], &mut visible);
        assert_eq!(culls.iter().map(|cull| cull.range.clone()).collect::<Vec<_>>(), vec![0..2, 2..5], "one range per view, back to back");
        assert_eq!(culls.iter().map(|cull| cull.levels).collect::<Vec<_>>(), vec![2, 2]);
        assert_eq!(visible, vec![3, 0, 3, 0, 1], "a camera drops records past its near plane; a shadow caster toward the light is kept; records beside or beyond the far plane are dropped; the finest level comes first");
    }

    #[test]
    fn a_view_with_nothing_visible_gets_an_empty_range() {
        let records = records(&[[0.0, 0.0, 500_000.0]]);
        let planes = frustum_planes(cascade_clip_from_world(10_000.0, 10_000.0));
        let mut visible = vec![7];
        let culls = cull_views(&mut PlacedRecords::default(), &records, &[(12, vec![0])], &EpochShifts::default(), &[planes], &mut visible);
        assert!(visible.is_empty());
        assert_eq!(culls[0].range, 0..0);
        assert_eq!(culls[0].levels, 0);
    }

    #[test]
    fn the_cull_places_each_record_by_its_epoch_shift() {
        let mut records = records(&[[0.0, 0.0, 600_000.0]]);
        records[0].set_epoch(3);
        let mut shifts = EpochShifts::default();
        shifts.0[3] = [0.0, 0.0, -620_000.0, 0.0];
        let planes = frustum_planes(cascade_clip_from_world(100_000.0, 100_000.0));
        let mut visible = Vec::new();
        cull_views(&mut PlacedRecords::default(), &records, &[(12, vec![0])], &shifts, &[planes], &mut visible);
        assert_eq!(visible, vec![0]);
    }

    #[test]
    fn dirty_slots_coalesce_into_sorted_contiguous_runs() {
        let mut dirty = vec![9, 3, 4, 4, 5, 20, 8];
        assert_eq!(record_runs(&mut dirty), vec![3..6, 8..10, 20..21]);
        assert!(dirty.is_empty());
    }

    #[test]
    fn the_frame_terms_follow_the_uniform_layout() {
        let terms = TerrainFrameTerms { planet_center: Vec3::new(1.0, 2.0, 3.0), tex_cam_frac: Vec3::new(4.0, 5.0, 6.0), sun_dir: Vec3::new(7.0, 8.0, 9.0), skip: 5 };
        let words = terms_words(&terms, 2.5);
        assert_eq!(words.len() as u64 * WORD_BYTES, FRAME_TERMS_BYTES);
        assert_eq!(words, [1.0, 2.0, 3.0, f32::from_bits(5), 4.0, 5.0, 6.0, 2.5, 7.0, 8.0, 9.0, 0.0]);
    }

    #[test]
    fn the_identity_mesh_entry_carries_no_lod_index_bits() {
        let flags = identity_mesh_uniform().flags;
        assert_eq!(flags & MeshFlags::LOD_INDEX_MASK.bits(), 0, "mesh[0] must read LOD index 0, not the mask");
        assert_ne!(flags & MeshFlags::SHADOW_RECEIVER.bits(), 0);
    }
}
