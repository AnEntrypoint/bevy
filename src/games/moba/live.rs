use super::game::Game;
use super::rules::MobaRules;
use super::{dispatch, draft_flow, hud};
use jayzee_engine::bots::{Bots, BotWorld};
use jayzee_engine::inventory::{inventory_slot, INV_SLOTS};
use jayzee_engine::world::EngineWorld;
use crate::shell::seam::{Engine, HudView, Order, OrderState, OutEvent, PlayerId, SceneUnit, Terrain, UnitView, MAX_SEATS};

pub struct MobaEngine {
    pub world: EngineWorld,
    pub rules: MobaRules,
}

impl MobaEngine {
    pub fn new(mut world: EngineWorld) -> Self {
        let mut rules = MobaRules::default();
        rules.load(&mut world);
        Self { world, rules }
    }
}

impl Engine for MobaEngine {
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String> {
        for order in accepted {
            dispatch::order(&mut Game { w: &mut self.world, r: &mut self.rules }, order)?;
        }
        Engine::tick(&mut self.world, &[])?;
        self.rules.on_tick(&mut self.world);
        Ok(())
    }
    fn take_out(&mut self) -> Vec<OutEvent> {
        std::mem::take(&mut self.rules.out)
    }
    fn hud(&self, seat: PlayerId) -> HudView {
        hud::view(&self.rules, seat)
    }
    fn is_visible(&self, seat: PlayerId, unit: u32) -> bool {
        Engine::is_visible(&self.world, seat, unit)
    }
    fn tick_number(&self) -> u32 {
        Engine::tick_number(&self.world)
    }
    fn hash(&self) -> u64 {
        Engine::hash(&self.world)
    }
    fn owner_of(&self, unit: u32) -> Option<PlayerId> {
        Engine::owner_of(&self.world, unit)
    }
    fn scene_units(&self) -> Vec<SceneUnit<'_>> {
        Engine::scene_units(&self.world)
    }
    fn view(&self, player: PlayerId) -> Vec<UnitView> {
        Engine::view(&self.world, player)
    }
    fn units_of(&self, player: PlayerId) -> Vec<u32> {
        Engine::units_of(&self.world, player)
    }
    fn bot_orders(&mut self, bots: &mut Bots, ticks: u32) -> Vec<Order> {
        Engine::bot_orders(&mut self.world, bots, ticks)
    }
    fn map_size(&self) -> (usize, usize) {
        Engine::map_size(&self.world)
    }
    fn cell_flags(&self) -> &[u8] {
        Engine::cell_flags(&self.world)
    }
    fn terrain(&self) -> Terrain {
        Engine::terrain(&self.world)
    }
    fn order_of(&self, unit: u32) -> Option<OrderState> {
        Engine::order_of(&self.world, unit)
    }
    fn is_structure(&self, unit: u32) -> bool {
        Engine::is_structure(&self.world, unit)
    }
    fn is_mobile(&self, unit: u32) -> bool {
        Engine::is_mobile(&self.world, unit)
    }
    fn hp_max(&self, unit: u32) -> i32 {
        Engine::hp_max(&self.world, unit)
    }
    fn draft_heroes(&mut self, seats: &[PlayerId]) {
        Engine::draft_heroes(&mut self.world, seats)
    }
    fn open_match(&mut self, codes: &[&str], calls: i64, debts: &[(PlayerId, i64)]) -> Result<(), &'static str> {
        draft_flow::open_match(&mut Game { w: &mut self.world, r: &mut self.rules }, codes, calls, debts)
    }
    fn seat_hero(&mut self, seat: PlayerId, hero: &str) -> bool {
        Engine::seat_hero(&mut self.world, seat, hero)
    }
    fn status(&self, seat: PlayerId) -> String {
        let world = &self.world;
        let hero = (0..world.n).find(|&u| world.alive[u] != 0 && world.is_hero(u) && world.owner(u) == seat);
        let base = world.base_of(seat).map_or_else(|| "none".to_owned(), |(x, y)| format!("{x},{y}"));
        let (pos, inventory) = match hero {
            Some(h) => {
                let (x, y) = world.position(h);
                let kinds: Vec<String> = (0..INV_SLOTS).map(|s| inventory_slot(world, h, s)).filter(|&(k, _)| k != 0).map(|(k, c)| format!("{k}:{c}")).collect();
                (format!("{x},{y}"), kinds.join(","))
            }
            None => ("none".to_owned(), String::new()),
        };
        let shop: Vec<String> = hero.map_or_else(Vec::new, |h| super::store::sellable_in_reach(world, h)).into_iter().map(|i| { let d = &world.cat.items[i]; format!("{}:{}:{}:{}:{}", i, d.cost, d.flags, d.stock_max, d.stock_initial) }).collect();
        let hero_text = hero.map_or_else(|| "none".to_owned(), |h| h.to_string());
        format!("hero={hero_text};pos={pos};base={base};gold={};inv={inventory};store={};shop={}", world.gold(seat), self.rules.store_log.join("|"), shop.join(","))
    }
    fn team_of(&self, player: PlayerId) -> u8 {
        self.world.team(player)
    }
    fn retire_other_teams(&mut self, team: u8) {
        let doomed: Vec<u32> = (0..MAX_SEATS as u8).filter(|&p| self.world.team(p) != team).flat_map(|p| Engine::units_of(&self.world, p)).collect();
        for unit in doomed {
            self.world.remove_unit(unit as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_engine::adapter::load_native;
    use crate::games::moba::action::{self, RuleAction, SettingKey};
    use crate::games::moba::spells::field::Field;
    use crate::shell::match_view::outcome_for;
    use crate::shell::seam::ACT_CAST;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const DARKNESS: &str = "night_stalker_darkness";
    const STORM_BOLT: &str = "sven_storm_bolt";
    const CAST_WAIT_TICKS: usize = 32;

    fn alive_of_team(w: &MobaEngine, team: u8) -> usize {
        (0..MAX_SEATS as u8).filter(|&p| Engine::team_of(w, p) == team).map(|p| Engine::units_of(w, p).len()).sum()
    }

    #[test]
    fn every_living_unit_reaches_the_scene_with_a_model_and_a_place_on_the_map() {
        let mut w = MobaEngine::new(load_native(IMAGE, RULES, 1024).expect("moba loads"));
        for _ in 0..64 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        let terrain = Engine::terrain(&w);
        let units = Engine::scene_units(&w);
        assert_eq!(units.len(), (0..w.world.n).filter(|&i| w.world.alive[i] != 0).count());
        for unit in &units {
            assert!(!unit.model.is_empty(), "unit {} names no model", unit.id);
            assert!(unit.x >= 0.0 && unit.x <= terrain.w as f32 && unit.y >= 0.0 && unit.y <= terrain.h as f32, "{unit:?}");
            assert!(unit.scale > 0.0 && unit.hp_max > 0, "{unit:?}");
        }
    }

    fn engine_of(field: Field) -> MobaEngine {
        MobaEngine { world: field.w, rules: field.r }
    }

    #[test]
    fn a_cast_ordered_by_the_shell_reaches_the_modules_on_cast() {
        let mut field = Field::of("night_stalker", "axe");
        field.learn(DARKNESS, 1);
        let caster = field.caster;
        let slot = field.game().slot_of(caster, DARKNESS).expect("the hero has darkness");
        let mut engine = engine_of(field);
        let order = Order::new(0, caster as u32, ACT_CAST, slot as i32, 0);
        Engine::tick(&mut engine, &[Order { aux: -1, ..order }]).expect("tick");
        for _ in 0..CAST_WAIT_TICKS {
            Engine::tick(&mut engine, &[]).expect("tick");
        }
        assert!(engine.world.counter(caster, "darkness_until") > 0);
    }

    #[test]
    fn a_shell_cast_on_a_unit_out_of_range_is_held_back_by_on_cast_request() {
        let mut field = Field::duel();
        field.learn(STORM_BOLT, 1);
        let (caster, foe) = (field.caster, field.foe);
        let slot = field.game().slot_of(caster, STORM_BOLT).expect("the hero has storm bolt");
        let (x, y) = (field.w.pos_x[foe], field.w.pos_y[foe]);
        let far = if x > 100 * 65_536 { -60 * 65_536 } else { 60 * 65_536 };
        assert!(field.w.set_position(foe, x + far, y));
        let order = Order { player: 0, unit: caster as u32, kind: ACT_CAST, x: slot as i32, y: 0, aux: foe as i32 };
        dispatch::order(&mut field.game(), &order).expect("the order is taken");
        assert!(field.r.m.spells.parked.contains_key(&caster));
        assert!(field.w.take_casts().is_empty());
    }

    #[test]
    fn a_rule_order_reaches_the_module_that_answers_it() {
        let mut engine = engine_of(Field::duel());
        let hero = (0..engine.world.n).find(|&u| engine.world.is_attributed(u) && engine.world.player[u] == 0).expect("a seated hero");
        let order = action::encode(0, hero as u32, &RuleAction::Setting { key: SettingKey::QuickCast(2), value: 1 });
        Engine::tick(&mut engine, &[order]).expect("tick");
        assert_eq!(engine.rules.settings[&0]["quickcast_2"], 1);
        let foreign = action::encode(1, hero as u32, &RuleAction::Glyph);
        assert!(Engine::tick(&mut engine, &[foreign]).is_err());
    }

    #[test]
    fn retiring_the_other_team_leaves_no_alive_units_there_and_the_outcome_is_a_win() {
        let mut w = MobaEngine::new(load_native(IMAGE, RULES, 1024).expect("moba loads"));
        for _ in 0..200 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        let local = Engine::team_of(&w, 0);
        assert!(alive_of_team(&w, local) > 0);
        assert!(alive_of_team(&w, 1 - local) > 0);
        Engine::retire_other_teams(&mut w, local);
        assert_eq!(alive_of_team(&w, 1 - local), 0);
        assert_eq!(outcome_for(alive_of_team(&w, local), alive_of_team(&w, 1 - local)), Some(true));
    }
}