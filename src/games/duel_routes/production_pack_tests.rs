use super::data::{PROD_IMAGE, PROD_MODULES, PROD_REPLAY, RULES};
use super::economy::EconomyStart;
use super::harness::{apply_before, encode_all, lines, tagged_from};
use super::harvest::Harvest;
use super::unit_rules::UnitRules;
use super::world::DuelWorld;

#[test]
fn the_production_pack_harvest_writes_the_lua_commands_at_every_tick() {
    let tagged = tagged_from(PROD_MODULES);
    let mut world = DuelWorld::load(PROD_IMAGE, RULES, PROD_REPLAY).expect("the production recording loads");
    let mut module = Harvest::default();
    for tick in 1..=1280u32 {
        world.step(&[]).expect("the replay steps");
        let mut sim = world.sim.clone();
        apply_before(&mut sim, &tagged, tick, "harvest");
        let mut out = Vec::new();
        module.on_tick(&mut sim, &mut out);
        assert_eq!(encode_all(&out), lines(&tagged, tick, "harvest"), "production pack harvest at tick {tick}");
    }
}

#[test]
fn the_production_pack_economy_and_unit_rules_write_the_lua_commands_at_every_tick() {
    let tagged = tagged_from(PROD_MODULES);
    let mut world = DuelWorld::load(PROD_IMAGE, RULES, PROD_REPLAY).expect("the production recording loads");
    let rules = UnitRules::load(&world.sim);
    let mut economy = EconomyStart::default();
    for tick in 1..=1280u32 {
        world.step(&[]).expect("the replay steps");
        let mut sim = world.sim.clone();
        apply_before(&mut sim, &tagged, tick, "economy_start");
        let mut out = Vec::new();
        economy.on_tick(&mut sim, &mut out);
        assert_eq!(encode_all(&out), lines(&tagged, tick, "economy_start"), "production pack economy at tick {tick}");
        let mut sim = world.sim.clone();
        apply_before(&mut sim, &tagged, tick, "unit_rules");
        let mut out = Vec::new();
        rules.on_tick(&mut sim, &mut out);
        assert_eq!(encode_all(&out), lines(&tagged, tick, "unit_rules"), "production pack unit_rules at tick {tick}");
    }
}
