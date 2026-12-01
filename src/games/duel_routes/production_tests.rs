use super::data::{PROD_IMAGE, PROD_MODULES, PROD_REPLAY, RULES};
use super::harness::{apply_after, apply_before, encode_all, lines, tagged_from};
use super::production::{Action, Production};
use super::world::DuelWorld;

const RESEARCH: [(u32, &str); 2] = [(200, "forged_plate"), (600, "swift_legs")];

#[test]
fn production_writes_the_lua_commands_at_every_tick() {
    let tagged = tagged_from(PROD_MODULES);
    let mut world = DuelWorld::load(PROD_IMAGE, RULES, PROD_REPLAY).expect("the production duel loads");
    let mut module = Production::default();
    let mut barracks = None;
    let mut checked = 0;
    for tick in 1..=1280u32 {
        world.step(&[]).expect("the replay steps");
        if barracks.is_none() {
            let index = world.sim.count() - 1;
            assert_eq!(world.sim.kind_name(index), Some("barracks"), "the last tick-zero spawn is the barracks");
            barracks = Some(index);
        }
        let mut sim = world.sim.clone();
        apply_before(&mut sim, &tagged, tick, "production");
        let mut out = Vec::new();
        module.on_tick(&mut sim, &mut out);
        if let Some(&(_, name)) = RESEARCH.iter().find(|(at, _)| *at == tick) {
            apply_after(&mut sim, &tagged, tick, "production");
            module
                .on_action(&mut sim, &mut out, Action::Research { unit: barracks.expect("the barracks is known"), name: name.to_owned() }, tick)
                .expect("the research is accepted");
        }
        assert_eq!(encode_all(&out), lines(&tagged, tick, "production"), "production at tick {tick}");
        checked += out.len();
    }
    assert_eq!(checked, tagged.iter().filter(|t| t.module == "production").count(), "every tagged production command is produced");
}
