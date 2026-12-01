use super::data::{parse_hashes, IMAGE, MOD_HASHES, PROD_HASHES, PROD_IMAGE, PROD_REPLAY, RULES};
use super::engine::{Input, NativeRun};
use replay::Command;

#[test]
fn the_native_duel_hashes_every_tick_the_same_as_the_mod_hosted_oracle() {
    let oracle = parse_hashes(MOD_HASHES).expect("the mod-hosted hash table parses");
    assert_eq!(oracle.len(), 1281);
    let mut run = NativeRun::load(IMAGE, RULES, Vec::new()).expect("the native duel loads");
    assert_eq!(run.initial_hash(), oracle[0], "tick 0 is the state before the orders");
    run.apply_start(&NativeRun::duel_orders());
    for &(tick, hash) in &oracle[1..] {
        assert_eq!(run.step(), (tick, hash), "the native hash at tick {tick}");
    }
}

#[test]
fn the_native_production_run_hashes_every_tick_the_same_as_its_mod_hosted_oracle() {
    let oracle = parse_hashes(PROD_HASHES).expect("the production hash table parses");
    assert_eq!(oracle.len(), 1281);
    let inputs = vec![
        (200, Input::Research { building: "barracks", name: "forged_plate" }),
        (600, Input::Research { building: "barracks", name: "swift_legs" }),
    ];
    let mut run = NativeRun::load(PROD_IMAGE, RULES, inputs).expect("the native production run loads");
    assert_eq!(run.initial_hash(), oracle[0], "tick 0 is the state before the tick-zero commands");
    let start: Vec<Command> = PROD_REPLAY
        .lines()
        .filter_map(|line| {
            let (tick, rest) = line.split_once(' ')?;
            (tick == "0").then(|| replay::decode_command_line(rest)).flatten()
        })
        .collect();
    assert!(!start.is_empty(), "the tick-zero commands are read from the recording");
    run.apply_start(&start);
    for &(tick, hash) in &oracle[1..] {
        assert_eq!(run.step(), (tick, hash), "the native production hash at tick {tick}");
    }
}
