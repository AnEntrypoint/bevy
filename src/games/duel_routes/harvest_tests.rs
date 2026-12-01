use super::data::{IMAGE, MOD_REPLAY, RULES};
use super::harness::{apply_before, encode_all, lines, tagged};
use super::harvest::Harvest;
use super::world::DuelWorld;

#[test]
fn harvest_writes_the_lua_commands_at_every_tick() {
    let tagged = tagged();
    let mut world = DuelWorld::load(IMAGE, RULES, MOD_REPLAY).expect("the mod-hosted duel loads");
    let mut module = Harvest::default();
    let mut checked = 0;
    for tick in 1..=1280u32 {
        world.step(&[]).expect("the replay steps");
        let mut sim = world.sim.clone();
        apply_before(&mut sim, &tagged, tick, "harvest");
        let mut out = Vec::new();
        module.on_tick(&mut sim, &mut out);
        assert_eq!(encode_all(&out), lines(&tagged, tick, "harvest"), "harvest at tick {tick}");
        checked += out.len();
    }
    assert_eq!(checked, tagged.iter().filter(|t| t.module == "harvest").count(), "every tagged harvest command is produced");
    assert!(module.queued.is_empty(), "the duel issues no queued harvest commands");
}
