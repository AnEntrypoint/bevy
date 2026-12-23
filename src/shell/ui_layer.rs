use bevy::ecs::entity::EntityIndexMap;
use bevy::prelude::*;
use bevy::render::sync_world::MainEntity;
use bevy::ui_render::{ExtractedUiNode, ExtractedUiNodes};

pub fn swap_items(commands: &mut Commands, nodes: &mut ExtractedUiNodes, layer: MainEntity, camera: Option<Entity>, items: impl IntoIterator<Item = ExtractedUiNode>) {
    let mut kept: Vec<Entity> = nodes.uinodes.remove(&layer).map(|(_, held)| held.keys().copied().collect()).unwrap_or_default();
    if !kept.is_empty() {
        nodes.changed.insert(layer);
    }
    kept.reverse();
    let mut placed: EntityIndexMap<ExtractedUiNode> = EntityIndexMap::default();
    if let Some(camera) = camera {
        for item in items {
            let entity = kept.pop().unwrap_or_else(|| commands.spawn_empty().id());
            placed.insert(entity, item);
        }
        if !placed.is_empty() {
            nodes.changed.insert(layer);
            nodes.uinodes.insert(layer, (camera, placed));
        }
    }
    for entity in kept {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::world::CommandQueue;
    use bevy::math::Affine2;
    use bevy::ui_render::ExtractedUiItem;

    fn item(z_order: f32) -> ExtractedUiNode {
        ExtractedUiNode { z_order, image: AssetId::default(), clip: None, transform: Affine2::IDENTITY, item: ExtractedUiItem::Glyphs { glyphs: Vec::new() } }
    }

    fn swap(world: &mut World, nodes: &mut ExtractedUiNodes, layer: MainEntity, camera: Entity, count: usize) -> Vec<Entity> {
        nodes.changed.clear();
        let mut queue = CommandQueue::default();
        swap_items(&mut Commands::new(&mut queue, world), nodes, layer, Some(camera), (0..count).map(|at| item(at as f32)));
        queue.apply(world);
        nodes.uinodes.get(&layer).map(|(_, held)| held.keys().copied().collect()).unwrap_or_default()
    }

    #[test]
    fn a_layer_keeps_its_items_and_an_empty_one_marks_nothing() {
        let mut world = World::new();
        let (camera, layer) = (world.spawn_empty().id(), MainEntity::from(world.spawn_empty().id()));
        let mut nodes = ExtractedUiNodes::default();
        assert!(swap(&mut world, &mut nodes, layer, camera, 0).is_empty() && nodes.changed.is_empty());
        let first = swap(&mut world, &mut nodes, layer, camera, 3);
        assert!(first.len() == 3 && nodes.changed.contains(&layer));
        let fewer = swap(&mut world, &mut nodes, layer, camera, 2);
        assert_eq!(fewer, first[..2]);
        assert!(world.get_entity(first[2]).is_err());
        assert!(swap(&mut world, &mut nodes, layer, camera, 0).is_empty() && nodes.changed.contains(&layer));
        assert!(first.iter().all(|&gone| world.get_entity(gone).is_err()));
        assert!(swap(&mut world, &mut nodes, layer, camera, 0).is_empty() && nodes.changed.is_empty());
    }
}
