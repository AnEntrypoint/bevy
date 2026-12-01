use replay::Command;

use super::data::{IMAGE, REPLAY, RULES, TESTDATA_MODULES};
use super::economy::EconomyStart;
use super::world::DuelWorld;

fn lines_of(module: &str) -> Vec<(u32, String)> {
    TESTDATA_MODULES
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let tick: u32 = parts.next()?.parse().ok()?;
            (parts.next()? == module).then(|| (tick, parts.next().unwrap_or_default().to_owned()))
        })
        .collect()
}

fn encode_all(commands: &[Command]) -> Vec<String> {
    commands.iter().map(Command::encode).collect()
}

#[test]
fn economy_start_writes_the_lua_commands_at_tick_one() {
    let mut world = DuelWorld::load(IMAGE, RULES, REPLAY).expect("the duel loads");
    world.step(&[]).expect("tick one");
    let mut sim = world.sim.clone();
    let mut module = EconomyStart::default();
    let mut out = Vec::new();
    module.on_tick(&mut sim, &mut out);
    let want = lines_of("economy_start");
    assert!(want.iter().all(|(tick, _)| *tick == 1), "the economy hook acts only at tick 1");
    assert_eq!(encode_all(&out), want.into_iter().map(|(_, line)| line).collect::<Vec<_>>());
}

#[test]
fn economy_start_is_silent_after_its_first_tick() {
    let mut world = DuelWorld::load(IMAGE, RULES, REPLAY).expect("the duel loads");
    world.step(&[]).expect("tick one");
    let mut sim = world.sim.clone();
    let mut module = EconomyStart::default();
    module.on_tick(&mut sim, &mut Vec::new());
    world.step(&[]).expect("tick two");
    let mut out = Vec::new();
    module.on_tick(&mut world.sim.clone(), &mut out);
    assert!(out.is_empty());
}
