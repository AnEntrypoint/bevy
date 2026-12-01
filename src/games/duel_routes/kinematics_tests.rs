use sim::Sim;

use super::data::{parse_hashes, STRESS_HASHES, STRESS_IMAGE, STRESS_REPLAY, STRESS_RULES};
use super::kinematics::seams;

fn start_commands() -> Vec<replay::Command> {
    STRESS_REPLAY
        .lines()
        .filter_map(|line| {
            let (tick, rest) = line.split_once(' ')?;
            (tick == "0").then(|| replay::decode_command_line(rest)).flatten()
        })
        .collect()
}

#[test]
fn the_native_kinematics_run_the_stress_recording_to_its_hash_at_every_tick() {
    let oracle = parse_hashes(STRESS_HASHES).expect("the stress hash table parses");
    assert_eq!(oracle.len(), 1281);
    let mut sim: Sim = sim::load(STRESS_IMAGE, 4096).expect("load the stress image");
    assert!(sim.set_attr_rules_text(STRESS_RULES), "the stress rules are accepted");
    sim.set_kinematic_seams(seams());
    let start = start_commands();
    assert!(!start.is_empty(), "the tick-zero commands are read from the recording");
    for command in &start {
        command.apply(&mut sim);
    }
    assert_eq!((sim.ticks(), sim.state_hash()), oracle[0], "the state after the tick-zero commands");
    for &(tick, hash) in &oracle[1..] {
        sim.tick_with_cadence(true, true);
        assert_eq!((sim.ticks(), sim.state_hash()), (tick, hash), "the native kinematics at tick {tick}");
    }
}
