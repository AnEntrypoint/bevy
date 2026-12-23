use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::render::sync_world::MainEntity;
use bevy::render::Extract;
use bevy::sprite::BorderRect;
use bevy::ui::{ComputedStackIndex, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, ResolvedBorderRadius};
use bevy::ui_render::{shader_flags, stack_z_offsets, ExtractedUiItem, ExtractedUiNode, ExtractedUiNodes, NodeType, UiCameraMap};

use super::ui_layer::swap_items;

const FRAME_BORDER: f32 = 1.0;
const FRAME_COLOUR: Color = Color::srgba(1.0, 1.0, 1.0, 0.8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub left: f32,
    pub top: f32,
    pub size: f32,
    pub colour: Color,
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct MapMarks {
    pub corner: Vec2,
    pub units: Vec<Mark>,
    pub view: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pixels {
    size: Vec2,
    border: BorderRect,
    from_middle: Vec2,
}

fn whole(value: Vec2) -> Vec2 {
    (value + 0.5).floor()
}

fn pixels_of(at: Vec2, wide: Vec2, border: f32, corner: Vec2, map_size: Vec2, scale: f32) -> Pixels {
    let edge = Vec2::splat(if border > 0.0 { (scale * border).floor().max(1.0) } else { 0.0 });
    let at = scale * at;
    let wide = (scale * wide).max(edge + edge);
    let start = scale * corner + at;
    let end = start + wide;
    let size = whole(end) - whole(start);
    Pixels {
        size,
        border: BorderRect { min_inset: whole(start + edge) - whole(start), max_inset: whole(end) - whole(end - edge) },
        from_middle: whole(at) + 0.5 * (size - map_size),
    }
}

fn drawn_box(pixels: Pixels, colour: Color, node_type: NodeType, map: Affine2, z_order: f32) -> ExtractedUiNode {
    ExtractedUiNode {
        z_order,
        image: AssetId::default(),
        clip: None,
        transform: map * Affine2::from_translation(pixels.from_middle),
        item: ExtractedUiItem::Node {
            color: colour.to_linear(),
            rect: Rect { min: Vec2::ZERO, max: pixels.size },
            atlas_scaling: None,
            flip_x: false,
            flip_y: false,
            border_radius: ResolvedBorderRadius::ZERO,
            border: pixels.border,
            node_type,
        },
    }
}

type LayerParts = (Entity, Ref<'static, MapMarks>, &'static ChildOf, &'static ComputedStackIndex, &'static ComputedUiTargetCamera, &'static InheritedVisibility);
type MapParts = (&'static ComputedNode, &'static UiGlobalTransform, &'static ComputedUiRenderTargetInfo);

pub fn extract_marks(mut commands: Commands, mut nodes: ResMut<ExtractedUiNodes>, layers: Extract<Query<LayerParts>>, maps: Extract<Query<MapParts>>, cameras: Extract<UiCameraMap>) {
    let mut cameras = cameras.get_mapper();
    for (layer, marks, map, stack, camera, visible) in &layers {
        let layer = MainEntity::from(layer);
        if !marks.is_changed() && !nodes.changed.contains(&layer) && !nodes.changed.contains(&MainEntity::from(map.parent())) {
            continue;
        }
        let Ok((node, transform, target)) = maps.get(map.parent()) else { continue };
        let shown = visible.get() && !node.is_empty();
        let (scale, map) = (target.scale_factor(), Affine2::from(transform));
        let z_order = stack.0 as f32 + stack_z_offsets::BACKGROUND_COLOR;
        let units = marks.units.iter().map(|mark| (Vec2::new(mark.left, mark.top), Vec2::splat(mark.size), 0.0, mark.colour, NodeType::Rect));
        let view = marks.view.map(|area| (area.min, area.size(), FRAME_BORDER, FRAME_COLOUR, NodeType::Border(shader_flags::BORDER_ALL)));
        let items = units.chain(view).map(|(at, wide, border, colour, node_type)| drawn_box(pixels_of(at, wide, border, marks.corner, node.size(), scale), colour, node_type, map, z_order));
        swap_items(&mut commands, &mut nodes, layer, cameras.map(camera).filter(|_| shown), items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::ui_test::{set_scale, settle, ui_app};

    #[test]
    fn a_mark_covers_the_pixels_a_laid_out_node_would_cover() {
        let map = [1047.25, 487.6, 224.0, 223.3];
        let boxes: Vec<(Vec2, Vec2, f32)> = (0..60)
            .map(|at| {
                let along = at as f32 * 3.717;
                (Vec2::new(along - 2.0, 219.0 - along * 0.93), Vec2::splat([4.0, 6.0, 8.0, 12.0][at % 4]), 0.0)
            })
            .chain([(Vec2::new(18.0, 169.0), Vec2::new(47.0, 19.0), FRAME_BORDER), (Vec2::new(5.0, 7.0), Vec2::ZERO, FRAME_BORDER)])
            .collect();
        for scale in [1.0, 1.25, 1.5, 2.0, 2.625] {
            let mut app = ui_app();
            set_scale(&mut app, scale);
            let root = app.world_mut().spawn(Node { position_type: PositionType::Absolute, left: Val::Px(map[0]), top: Val::Px(map[1]), width: Val::Px(map[2]), height: Val::Px(map[3]), ..default() }).id();
            let nodes: Vec<Entity> = boxes
                .iter()
                .map(|&(at, wide, border)| {
                    let node = Node { position_type: PositionType::Absolute, left: Val::Px(at.x), top: Val::Px(at.y), width: Val::Px(wide.x), height: Val::Px(wide.y), border: UiRect::all(Val::Px(border)), ..default() };
                    app.world_mut().spawn((node, ChildOf(root))).id()
                })
                .collect();
            settle(&mut app);
            let world = app.world();
            assert_eq!(world.get::<ComputedUiRenderTargetInfo>(root).map(ComputedUiRenderTargetInfo::scale_factor), Some(scale));
            let held = world.get::<ComputedNode>(root).expect("the map is laid out");
            let middle = Affine2::from(world.get::<UiGlobalTransform>(root).expect("the map is placed"));
            for (&(at, wide, border), &node) in boxes.iter().zip(&nodes) {
                let laid = world.get::<ComputedNode>(node).expect("laid out");
                let placed = Affine2::from(world.get::<UiGlobalTransform>(node).expect("placed"));
                let pixels = pixels_of(at, wide, border, Vec2::new(map[0], map[1]), held.size(), scale);
                assert_eq!((pixels.size, pixels.border), (laid.size(), laid.border()), "at {at} wide {wide} scale {scale}");
                assert_eq!((middle * Affine2::from_translation(pixels.from_middle)).translation, placed.translation, "at {at} wide {wide} scale {scale}");
            }
        }
    }
}
