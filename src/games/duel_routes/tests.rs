use super::data::{DuelData, FILES};
use super::hash::{data_hash, DuelHashLog};
use super::DuelRoutesPlugin;
use bevy::prelude::*;

#[test]
fn plugin_hashes_the_loaded_data_every_fixed_tick() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, DuelRoutesPlugin));
    app.finish();
    app.cleanup();
    let expected = data_hash(&FILES);
    for _ in 0..5 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let log = app.world().resource::<DuelHashLog>();
    assert_eq!(log.ticks.len(), 5);
    assert!(log.ticks.iter().all(|(_, hash)| *hash == expected));
    assert_eq!(log.ticks.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    assert!(app.world().resource::<DuelData>().text("map.osd").is_some());
}

#[test]
fn data_hash_changes_when_a_byte_changes() {
    let original = data_hash(&FILES);
    let mut changed = FILES.to_vec();
    changed[0] = ("0_names.osd", "x");
    assert_ne!(original, data_hash(&changed));
    assert_eq!(original, data_hash(&FILES));
}
