use super::data::{parse_hashes, IMAGE, MOD_HASHES, RULES};
use super::engine::NativeDuel;

#[test]
fn the_native_duel_hashes_every_tick_the_same_as_the_mod_hosted_oracle() {
    let oracle = parse_hashes(MOD_HASHES).expect("the mod-hosted hash table parses");
    assert_eq!(oracle.len(), 1281);
    let mut duel = NativeDuel::load(IMAGE, RULES).expect("the native duel loads");
    assert_eq!(duel.initial_hash(), oracle[0], "tick 0 is the state before the orders");
    duel.orders();
    for &(tick, hash) in &oracle[1..] {
        assert_eq!(duel.step(), (tick, hash), "the native hash at tick {tick}");
    }
}
