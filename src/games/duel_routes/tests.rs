use super::*;
use bevy::prelude::*;

fn run_ticks(ticks: usize) -> Vec<(u32, u64)> {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, DuelRoutesPlugin));
    app.finish();
    app.cleanup();
    for _ in 0..ticks {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.world().resource::<DuelHashLog>().ticks.clone()
}

fn first_mismatch(got: &[(u32, u64)], want: &[(u32, u64)]) -> Option<usize> {
    (0..got.len().max(want.len())).find(|&i| got.get(i) != want.get(i))
}

#[test]
fn the_oracle_table_parses_one_line_per_tick() {
    let oracle = parse_hashes(HASHES).expect("the committed hash table parses");
    assert_eq!(oracle.len(), 1281);
    assert_eq!(oracle[0].0, 0);
    assert_eq!(oracle[1280].0, 1280);
}

#[test]
fn the_plugin_hashes_every_tick_the_same_as_the_oracle() {
    let oracle = parse_hashes(HASHES).expect("the committed hash table parses");
    let got = run_ticks(oracle.len() - 1);
    assert_eq!(first_mismatch(&got, &oracle[1..]), None, "every tick's hash from 1 to 1280 matches the oracle");
}

#[test]
fn a_changed_oracle_hash_is_caught_at_its_tick() {
    let oracle = parse_hashes(HASHES).expect("the committed hash table parses");
    let got = run_ticks(oracle.len() - 1);
    let mut bad = oracle[1..].to_vec();
    bad[639].1 ^= 1;
    assert_eq!(first_mismatch(&got, &bad), Some(639));
}
