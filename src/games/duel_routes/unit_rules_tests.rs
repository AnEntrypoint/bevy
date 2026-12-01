use super::data::{IMAGE, MOD_REPLAY, RULES};
use super::harness::{apply_before, encode_all, lines, tagged};
use super::unit_rules::UnitRules;
use super::world::DuelWorld;

#[test]
fn unit_rules_writes_the_lua_commands_at_every_tick() {
    let tagged = tagged();
    let mut world = DuelWorld::load(IMAGE, RULES, MOD_REPLAY).expect("the mod-hosted duel loads");
    let rules = UnitRules::load(&world.sim);
    let mut checked = 0;
    for tick in 1..=1280u32 {
        world.step(&[]).expect("the replay steps");
        let mut sim = world.sim.clone();
        apply_before(&mut sim, &tagged, tick, "unit_rules");
        let mut out = Vec::new();
        rules.on_tick(&mut sim, &mut out);
        assert_eq!(encode_all(&out), lines(&tagged, tick, "unit_rules"), "unit_rules at tick {tick}");
        checked += out.len();
    }
    assert_eq!(checked, tagged.iter().filter(|t| t.module == "unit_rules").count(), "every tagged unit_rules command is produced");
}
