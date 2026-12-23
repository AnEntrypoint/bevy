use core::ops::Range;

use bevy_asset::{AssetEvent, AssetId};
use bevy_color::ColorToComponents;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::prelude::*;
use bevy_image::prelude::*;
use bevy_math::Vec2;
use bevy_platform::collections::HashMap;
use bevy_render::{
    render_asset::RenderAssets,
    render_phase::{PhaseItem, ViewSortedRenderPhases},
    render_resource::*,
    renderer::{RenderDevice, RenderQueue},
    sync_world::{MainEntity, MainEntityHashMap, MainEntityHashSet},
    texture::GpuImage,
    view::{ExtractedView, RetainedViewEntity, ViewUniforms},
};
use bevy_sprite_render::SpriteAssetEvents;
use bytemuck::{Pod, Zeroable};
use std::mem;

use crate::box_shadow::ExtractedBoxShadows;
use crate::clipping::clip_polygon;
use crate::gradient::ExtractedGradients;
use crate::ui_texture_slice_pipeline::ExtractedUiTextureSlices;
use crate::{
    shader_flags, ExtractedUiItem, ExtractedUiNode, ExtractedUiNodes, ImageNodeBindGroups,
    NodeType, TransparentUi, UiAntiAlias, UiBatch, UiCameraView, UiPipeline, QUAD_VERTEX_POSITIONS,
};

const SMALLEST_ROOM: usize = 4;
const JOINED_GAP: u32 = 32;
const KEPT_WITHOUT_PACKING: usize = 4096;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct UiRedrawDecided;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiRedrawCounts {
    pub frames: u64,
    pub redraws: u64,
    pub nodes_built: u64,
    pub vertex_bytes: u64,
    pub index_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DrawnView {
    camera: Entity,
    view: RetainedViewEntity,
    target_format: TextureFormat,
    anti_alias: bool,
}

#[derive(Resource, Default)]
pub struct UiRedraw {
    pub every_frame: bool,
    pub counts: UiRedrawCounts,
    needed: bool,
    changed: MainEntityHashSet,
    views: Vec<DrawnView>,
}

impl UiRedraw {
    pub fn is_needed(&self) -> bool {
        self.needed
    }
}

pub fn ui_redraw_needed(redraw: Res<UiRedraw>) -> bool {
    redraw.needed
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub(crate) struct UiVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub flags: u32,
    pub radius: [[f32; 4]; 2],
    pub border: [f32; 4],
    pub size: [f32; 2],
    pub point: [f32; 2],
}

struct Slot {
    first: u32,
    room: u32,
    image_size: Option<Vec2>,
    polygons: Vec<u8>,
}

#[derive(Default)]
struct VertexStore {
    vertices: Vec<UiVertex>,
    slots: EntityHashMap<Slot>,
    owned: MainEntityHashMap<Vec<Entity>>,
    free: Vec<Vec<u32>>,
    held: usize,
    written: Vec<Range<u32>>,
    built: u64,
    scratch: Vec<UiVertex>,
}

impl VertexStore {
    fn give_back(&mut self, slot: &Slot) {
        if slot.room == 0 {
            return;
        }
        let class = slot.room.ilog2() as usize;
        if self.free.len() <= class {
            self.free.resize_with(class + 1, Vec::new);
        }
        self.free[class].push(slot.first);
        self.held -= slot.room as usize;
    }

    fn forget(&mut self, owner: MainEntity) {
        for item in self.owned.remove(&owner).unwrap_or_default().into_iter().rev() {
            if let Some(slot) = self.slots.remove(&item) {
                self.give_back(&slot);
            }
        }
    }

    fn take_room(&mut self, count: usize) -> (u32, u32) {
        if count == 0 {
            return (0, 0);
        }
        let room = count.next_power_of_two().max(SMALLEST_ROOM);
        self.held += room;
        let class = room.ilog2() as usize;
        if let Some(first) = self.free.get_mut(class).and_then(Vec::pop) {
            return (first, room as u32);
        }
        let first = self.vertices.len();
        self.vertices.resize(first + room, UiVertex::zeroed());
        (first as u32, room as u32)
    }

    fn pack_when_sparse(&mut self) {
        if self.vertices.len() > KEPT_WITHOUT_PACKING && self.held < self.vertices.len() / 4 {
            self.vertices.clear();
            self.slots.clear();
            self.owned.clear();
            self.free.clear();
            self.held = 0;
        }
    }

    fn place(
        &mut self,
        owner: MainEntity,
        item: Entity,
        node: &ExtractedUiNode,
        image_size: Option<Vec2>,
    ) -> &Slot {
        let known = self.slots.get(&item).map(|slot| slot.image_size == image_size);
        if known != Some(true) {
            if let Some(slot) = self.slots.remove(&item) {
                self.give_back(&slot);
            }
            if known.is_none() {
                self.owned.entry(owner).or_default().push(item);
            }
            let mut scratch = mem::take(&mut self.scratch);
            let mut polygons = Vec::new();
            scratch.clear();
            build_node(node, image_size, &mut scratch, &mut polygons);
            let (first, room) = self.take_room(scratch.len());
            let range = first as usize..first as usize + scratch.len();
            let place = &mut self.vertices[range];
            if bytemuck::cast_slice::<_, u8>(place) != bytemuck::cast_slice::<_, u8>(&scratch) {
                place.copy_from_slice(&scratch);
                self.written.push(first..first + scratch.len() as u32);
            }
            self.scratch = scratch;
            self.built += 1;
            self.slots.insert(item, Slot { first, room, image_size, polygons });
        }
        &self.slots[&item]
    }

    fn written_spans(&mut self) -> Vec<Range<u32>> {
        let mut written = mem::take(&mut self.written);
        written.sort_unstable_by_key(|range| range.start);
        let mut spans: Vec<Range<u32>> = Vec::new();
        for range in written.drain(..) {
            match spans.last_mut() {
                Some(last) if range.start <= last.end + JOINED_GAP => {
                    last.end = last.end.max(range.end);
                }
                _ => spans.push(range),
            }
        }
        self.written = written;
        spans
    }
}

fn differing_span(before: &[u32], after: &[u32]) -> Range<usize> {
    let shared = before.len().min(after.len());
    let start = (0..shared)
        .find(|&at| before[at] != after[at])
        .unwrap_or(shared);
    if after.len() > before.len() {
        return start..after.len();
    }
    let end = (start..shared)
        .rev()
        .find(|&at| before[at] != after[at])
        .map_or(start, |last| last + 1);
    start..end
}

#[derive(Default)]
struct GrowingBuffer {
    buffer: Option<Buffer>,
    bytes: usize,
}

impl GrowingBuffer {
    fn upload(
        &mut self,
        label: &'static str,
        usage: BufferUsages,
        contents: &[u8],
        spans: impl Iterator<Item = Range<usize>>,
        device: &RenderDevice,
        queue: &RenderQueue,
    ) -> u64 {
        if contents.is_empty() {
            return 0;
        }
        if self.buffer.is_none() || contents.len() > self.bytes {
            self.bytes = contents.len().next_power_of_two();
            let buffer = device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: self.bytes as u64,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, contents);
            self.buffer = Some(buffer);
            return contents.len() as u64;
        }
        let Some(buffer) = &self.buffer else {
            return 0;
        };
        let mut sent = 0;
        for span in spans.filter(|span| !span.is_empty()) {
            sent += span.len() as u64;
            queue.write_buffer(buffer, span.start as u64, &contents[span]);
        }
        sent
    }
}

#[derive(Resource, Default)]
pub struct UiMeta {
    store: VertexStore,
    indices: Vec<u32>,
    vertex_buffer: GrowingBuffer,
    index_buffer: GrowingBuffer,
    images: HashMap<AssetId<Image>, Option<TextureViewId>>,
    drawn: bool,
    pub(crate) view_bind_group: Option<BindGroup>,
}

impl UiMeta {
    pub(crate) fn vertex_buffer(&self) -> Option<&Buffer> {
        self.vertex_buffer.buffer.as_ref()
    }

    pub(crate) fn index_buffer(&self) -> Option<&Buffer> {
        self.index_buffer.buffer.as_ref()
    }
}

pub fn decide_ui_redraw(
    mut commands: Commands,
    redraw: ResMut<UiRedraw>,
    ui_meta: ResMut<UiMeta>,
    extracted_uinodes: Res<ExtractedUiNodes>,
    others: (
        Res<ExtractedBoxShadows>,
        Res<ExtractedGradients>,
        Res<ExtractedUiTextureSlices>,
    ),
    gpu_images: Res<RenderAssets<GpuImage>>,
    events: Res<SpriteAssetEvents>,
    mut image_bind_groups: ResMut<ImageNodeBindGroups>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
    render_views: Query<(Entity, &UiCameraView, Option<&UiAntiAlias>), With<ExtractedView>>,
    camera_views: Query<&ExtractedView>,
    batches: Query<Entity, With<UiBatch>>,
) {
    let redraw = redraw.into_inner();
    let ui_meta = ui_meta.into_inner();
    let (shadows, gradients, slices) = others;
    redraw.counts.frames += 1;
    redraw.changed.extend(extracted_uinodes.changed.iter().copied());

    let views: Vec<DrawnView> = render_views
        .iter()
        .filter_map(|(camera, ui_view, anti_alias)| {
            let view = camera_views.get(ui_view.0).ok()?;
            Some(DrawnView {
                camera,
                view: view.retained_view_entity,
                target_format: view.target_format,
                anti_alias: matches!(anti_alias, None | Some(UiAntiAlias::On)),
            })
        })
        .collect();

    let mut images_moved = false;
    for event in &events.images {
        if let AssetEvent::Modified { id } | AssetEvent::Removed { id } = event {
            image_bind_groups.values.remove(id);
            images_moved |= ui_meta.images.contains_key(id);
        }
    }
    for (id, drawn) in &ui_meta.images {
        if gpu_images.get(*id).map(|image| image.texture_view.id()) != *drawn {
            image_bind_groups.values.remove(id);
            images_moved = true;
        }
    }

    redraw.needed = redraw.every_frame
        || !ui_meta.drawn
        || images_moved
        || !redraw.changed.is_empty()
        || redraw.views != views
        || !shadows.box_shadows.is_empty()
        || !gradients.items.is_empty()
        || !slices.slices.is_empty();
    redraw.views = views;
    if !redraw.needed {
        return;
    }

    ui_meta.drawn = false;
    for batch in &batches {
        commands.entity(batch).remove::<UiBatch>();
    }
    let drawn_phases: Vec<RetainedViewEntity> = phases.keys().copied().collect();
    for view in drawn_phases {
        phases.prepare_for_new_frame(view);
    }
}

pub fn prepare_ui_view_bind_group(
    render_device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
    view_uniforms: Res<ViewUniforms>,
    ui_pipeline: Res<UiPipeline>,
    mut ui_meta: ResMut<UiMeta>,
) {
    if let Some(view_binding) = view_uniforms.uniforms.binding() {
        ui_meta.view_bind_group = Some(render_device.create_bind_group(
            "ui_view_bind_group",
            &pipeline_cache.get_bind_group_layout(&ui_pipeline.view_layout),
            &BindGroupEntries::single(view_binding),
        ));
    }
}

pub fn prepare_uinodes(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    redraw: ResMut<UiRedraw>,
    ui_meta: ResMut<UiMeta>,
    extracted_uinodes: Res<ExtractedUiNodes>,
    ui_pipeline: Res<UiPipeline>,
    mut image_bind_groups: ResMut<ImageNodeBindGroups>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
) {
    let redraw = redraw.into_inner();
    let ui_meta = ui_meta.into_inner();
    let store = &mut ui_meta.store;

    for owner in redraw.changed.drain() {
        store.forget(owner);
    }
    store.pack_when_sparse();
    ui_meta.images.clear();

    let mut batches: Vec<(Entity, UiBatch)> = Vec::new();
    let mut indices: Vec<u32> = Vec::with_capacity(ui_meta.indices.len());
    let mut sized_image: Option<(AssetId<Image>, Option<Vec2>)> = None;

    for ui_phase in phases.values_mut() {
        let mut batch_item_index = 0;
        let mut batch_image_handle = None;

        for item_index in 0..ui_phase.items.len() {
            let item = &mut ui_phase.items[item_index];
            let (owner, entity) = (item.main_entity(), item.entity());
            let Some(node) = extracted_uinodes
                .uinodes
                .get(&owner)
                .and_then(|(_, sub_uinodes)| sub_uinodes.get(&entity))
            else {
                batch_image_handle = None;
                continue;
            };

            item.batch_range = (item_index as u32)..(item_index as u32);

            let image_size = match sized_image {
                Some((id, size)) if id == node.image => size,
                _ => {
                    let image = gpu_images.get(node.image);
                    ui_meta
                        .images
                        .insert(node.image, image.map(|image| image.texture_view.id()));
                    let size = image.map(|image| image.size_2d().as_vec2());
                    sized_image = Some((node.image, size));
                    size
                }
            };

            let plain = AssetId::default();
            let starts_batch = batch_image_handle.is_none()
                || batches.is_empty()
                || (batch_image_handle != Some(plain)
                    && node.image != plain
                    && batch_image_handle != Some(node.image));
            let names_image = batch_image_handle == Some(plain) && node.image != plain;
            if starts_batch || names_image {
                let Some(gpu_image) = gpu_images.get(node.image) else {
                    continue;
                };
                if starts_batch {
                    batch_item_index = item_index;
                    let start = indices.len() as u32;
                    batches.push((
                        entity,
                        UiBatch {
                            range: start..start,
                            image: node.image,
                        },
                    ));
                } else if let Some((_, batch)) = batches.last_mut() {
                    batch.image = node.image;
                }
                batch_image_handle = Some(node.image);
                image_bind_groups
                    .values
                    .entry(node.image)
                    .or_insert_with(|| {
                        render_device.create_bind_group(
                            "ui_material_bind_group",
                            &pipeline_cache.get_bind_group_layout(&ui_pipeline.image_layout),
                            &BindGroupEntries::sequential((
                                &gpu_image.texture_view,
                                &gpu_image.sampler,
                            )),
                        )
                    });
            }

            let textured = node.image != plain || matches!(node.item, ExtractedUiItem::Glyphs { .. });
            let slot = store.place(owner, entity, node, image_size.filter(|_| textured));
            let mut corner = slot.first;
            for &corners in &slot.polygons {
                for next in 1..u32::from(corners) - 1 {
                    indices.extend([corner, corner + next, corner + next + 1]);
                }
                corner += u32::from(corners);
            }
            if slot.polygons.is_empty() && matches!(node.item, ExtractedUiItem::Node { .. }) {
                continue;
            }

            if let Some((_, batch)) = batches.last_mut() {
                batch.range.end = indices.len() as u32;
            }
            ui_phase.items[batch_item_index].batch_range_mut().end += 1;
        }
    }

    let vertex_size = size_of::<UiVertex>();
    let vertex_spans = store.written_spans();
    let index_span = differing_span(&ui_meta.indices, &indices);
    ui_meta.indices = indices;
    redraw.counts.redraws += 1;
    redraw.counts.nodes_built += mem::take(&mut store.built);
    redraw.counts.vertex_bytes += ui_meta.vertex_buffer.upload(
        "ui_vertices",
        BufferUsages::VERTEX,
        bytemuck::cast_slice(&store.vertices),
        vertex_spans
            .into_iter()
            .map(|span| span.start as usize * vertex_size..span.end as usize * vertex_size),
        &render_device,
        &render_queue,
    );
    redraw.counts.index_bytes += ui_meta.index_buffer.upload(
        "ui_indices",
        BufferUsages::INDEX,
        bytemuck::cast_slice(&ui_meta.indices),
        core::iter::once(
            index_span.start * size_of::<u32>()..index_span.end * size_of::<u32>(),
        ),
        &render_device,
        &render_queue,
    );
    ui_meta.drawn = true;
    commands.try_insert_batch(batches);
}

fn build_node(
    node: &ExtractedUiNode,
    image_size: Option<Vec2>,
    built: &mut Vec<UiVertex>,
    polygons: &mut Vec<u8>,
) {
    match &node.item {
        ExtractedUiItem::Node {
            atlas_scaling,
            flip_x,
            flip_y,
            border_radius,
            border,
            node_type,
            rect,
            color,
        } => {
            let mut flags = if image_size.is_some() {
                shader_flags::TEXTURED
            } else {
                shader_flags::UNTEXTURED
            };
            let rect_size = rect.size();
            let points = QUAD_VERTEX_POSITIONS.map(|pos| pos * rect_size);
            let positions = points.map(|pos| node.transform.transform_point2(pos));
            let uvs = match image_size {
                None => [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
                Some(image_size) => {
                    let mut uinode_rect = *rect;
                    let atlas_extent = atlas_scaling
                        .map(|scaling| image_size * scaling)
                        .unwrap_or(uinode_rect.max);
                    if *flip_x {
                        mem::swap(&mut uinode_rect.max.x, &mut uinode_rect.min.x);
                    }
                    if *flip_y {
                        mem::swap(&mut uinode_rect.max.y, &mut uinode_rect.min.y);
                    }
                    [
                        Vec2::new(uinode_rect.min.x, uinode_rect.min.y),
                        Vec2::new(uinode_rect.max.x, uinode_rect.min.y),
                        Vec2::new(uinode_rect.max.x, uinode_rect.max.y),
                        Vec2::new(uinode_rect.min.x, uinode_rect.max.y),
                    ]
                    .map(|pos| pos / atlas_extent)
                }
            };
            let color = color.to_f32_array();
            match *node_type {
                NodeType::Border(border_flags) => flags |= border_flags,
                NodeType::Inverted => flags |= shader_flags::INVERT,
                NodeType::Rect => {}
            }
            let corners = clip_polygon(
                node.clip.as_ref(),
                &[
                    (positions[0], (uvs[0], points[0])),
                    (positions[1], (uvs[1], points[1])),
                    (positions[2], (uvs[2], points[2])),
                    (positions[3], (uvs[3], points[3])),
                ],
                |a, b, t| (a.0.lerp(b.0, t), a.1.lerp(b.1, t)),
            );
            if corners.is_empty() {
                return;
            }
            polygons.push(corners.len() as u8);
            built.extend(corners.iter().map(|&(position, (uv, point))| UiVertex {
                position: position.extend(0.).into(),
                uv: uv.into(),
                color,
                flags,
                radius: (*border_radius).into(),
                border: [
                    border.min_inset.x,
                    border.min_inset.y,
                    border.max_inset.x,
                    border.max_inset.y,
                ],
                size: rect_size.into(),
                point: point.into(),
            }));
        }
        ExtractedUiItem::Glyphs { glyphs } => {
            let Some(atlas_extent) = image_size else {
                return;
            };
            for glyph in glyphs {
                let color = glyph.color.to_f32_array();
                let rect = glyph.rect;
                let rect_size = rect.size();
                let positions = QUAD_VERTEX_POSITIONS.map(|pos| {
                    node.transform
                        .transform_point2(glyph.translation + pos * rect_size)
                });
                let corners = clip_polygon(
                    node.clip.as_ref(),
                    &[
                        (positions[0], Vec2::new(rect.min.x, rect.min.y) / atlas_extent),
                        (positions[1], Vec2::new(rect.max.x, rect.min.y) / atlas_extent),
                        (positions[2], Vec2::new(rect.max.x, rect.max.y) / atlas_extent),
                        (positions[3], Vec2::new(rect.min.x, rect.max.y) / atlas_extent),
                    ],
                    Vec2::lerp,
                );
                if corners.is_empty() {
                    continue;
                }
                polygons.push(corners.len() as u8);
                built.extend(corners.iter().map(|&(position, uv)| UiVertex {
                    position: position.extend(0.).into(),
                    uv: uv.into(),
                    color,
                    flags: shader_flags::TEXTURED,
                    radius: [[0.0; 4]; 2],
                    border: [0.0; 4],
                    size: rect_size.into(),
                    point: [0.0; 2],
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_color::LinearRgba;
    use bevy_math::{Affine2, Rect};
    use bevy_sprite::BorderRect;
    use bevy_ui::ResolvedBorderRadius;

    fn owner(at: u32) -> MainEntity {
        MainEntity::from(Entity::from_raw_u32(at).expect("a small index"))
    }

    fn item(at: u32) -> Entity {
        Entity::from_raw_u32(1000 + at).expect("a small index")
    }

    fn square(x: f32) -> ExtractedUiNode {
        ExtractedUiNode {
            z_order: 0.0,
            image: AssetId::default(),
            clip: None,
            transform: Affine2::from_translation(Vec2::new(x, 0.0)),
            item: ExtractedUiItem::Node {
                color: LinearRgba::WHITE,
                rect: Rect::from_corners(Vec2::ZERO, Vec2::splat(10.0)),
                atlas_scaling: None,
                flip_x: false,
                flip_y: false,
                border_radius: ResolvedBorderRadius::ZERO,
                border: BorderRect::ZERO,
                node_type: NodeType::Rect,
            },
        }
    }

    fn left_of(store: &VertexStore, at: u32) -> f32 {
        store.vertices[store.slots[&item(at)].first as usize].position[0]
    }

    #[test]
    fn only_the_node_that_changed_is_built_and_written_again() {
        let mut store = VertexStore::default();
        for at in 0..100 {
            store.place(owner(at), item(at), &square(at as f32), None);
        }
        assert_eq!(store.built, 100);
        assert_eq!(store.written_spans(), vec![0..400]);
        for at in 0..100 {
            store.place(owner(at), item(at), &square(at as f32), None);
        }
        assert_eq!((store.built, store.written_spans().len()), (100, 0));
        store.forget(owner(40));
        store.place(owner(40), item(140), &square(500.0), None);
        assert_eq!(store.written_spans(), vec![160..164]);
        assert_eq!((store.built, store.vertices.len()), (101, 400));
        assert_eq!(left_of(&store, 140), 495.0);
        assert_eq!(left_of(&store, 41), 36.0);
    }

    #[test]
    fn a_node_marked_as_changed_that_looks_the_same_writes_nothing() {
        let mut store = VertexStore::default();
        store.place(owner(1), item(1), &square(3.0), None);
        store.place(owner(1), item(2), &square(4.0), None);
        store.written_spans();
        store.forget(owner(1));
        store.place(owner(1), item(3), &square(3.0), None);
        store.place(owner(1), item(4), &square(4.0), None);
        assert_eq!(store.written_spans(), Vec::<Range<u32>>::new());
    }

    #[test]
    fn an_image_of_another_size_gives_the_node_new_texture_corners() {
        let mut store = VertexStore::default();
        let mut picture = square(0.0);
        if let ExtractedUiItem::Node { atlas_scaling, .. } = &mut picture.item {
            *atlas_scaling = Some(Vec2::ONE);
        }
        let first = store.place(owner(1), item(1), &picture, Some(Vec2::splat(10.0))).first as usize;
        assert_eq!(store.vertices[first + 2].uv, [1.0, 1.0]);
        let first = store.place(owner(1), item(1), &picture, Some(Vec2::splat(20.0))).first as usize;
        assert_eq!(store.vertices[first + 2].uv, [0.5, 0.5]);
        store.forget(owner(1));
        assert_eq!((store.held, store.slots.len(), store.owned.len()), (0, 0, 0));
    }

    #[test]
    fn a_mostly_empty_store_is_packed() {
        let mut store = VertexStore::default();
        for at in 0..2000 {
            store.place(owner(at), item(at), &square(at as f32), None);
        }
        for at in 100..2000 {
            store.forget(owner(at));
        }
        store.pack_when_sparse();
        assert_eq!((store.vertices.len(), store.slots.len()), (0, 0));
    }

    #[test]
    fn only_the_indices_between_the_first_and_last_difference_are_sent() {
        assert_eq!(differing_span(&[1, 2, 3, 4], &[1, 2, 3, 4]), 4..4);
        assert_eq!(differing_span(&[1, 2, 3, 4], &[1, 9, 8, 4]), 1..3);
        assert_eq!(differing_span(&[1, 2, 3, 4], &[1, 2]), 2..2);
        assert_eq!(differing_span(&[1, 2], &[1, 2, 3]), 2..3);
    }
}
