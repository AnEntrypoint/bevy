use super::game::Game;
use super::rules::MobaRules;
use super::{dispatch, draft_flow, hud, trees};
use jayzee_engine::bots::{Bots, BotWorld};
use jayzee_engine::diplomacy::CONTROLLER_COMPUTER;
use jayzee_engine::draft_data::Roster;
use jayzee_engine::hash::live_hash;
use jayzee_engine::inventory::{inventory_slot, INV_SLOTS};
use jayzee_engine::world::EngineWorld;
use crate::shell::seam::{Engine, HudView, Order, OrderState, OutEvent, PlayerId, SceneUnit, Terrain, UnitView, MAX_SEATS};

pub struct MobaEngine {
    pub world: EngineWorld,
    pub rules: MobaRules,
}

impl MobaEngine {
    pub fn new(mut world: EngineWorld) -> Self {
        let mut rules = MobaRules { live: true, ..MobaRules::default() };
        rules.load(&mut world);
        trees::clear_lane_points(&mut world);
        world.paths.keeps_ready_fields = true;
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
        if usize::from(seat) >= MAX_SEATS {
            return self.world.alive.get(unit as usize).is_some_and(|&alive| alive != 0);
        }
        Engine::is_visible(&self.world, seat, unit)
    }
    fn is_deniable(&self, seat: PlayerId, unit: u32) -> bool {
        Engine::is_deniable(&self.world, seat, unit)
    }
    fn tick_number(&self) -> u32 {
        Engine::tick_number(&self.world)
    }
    fn hash(&self) -> u64 {
        live_hash(&self.world)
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
    fn roster(&self) -> &'static Roster {
        Engine::roster(&self.world)
    }
    fn draft_heroes(&mut self, seats: &[PlayerId]) {
        Engine::draft_heroes(&mut self.world, seats)
    }
    fn open_match(&mut self, codes: &[&str], calls: i64, debts: &[(PlayerId, i64)]) -> Result<(), &'static str> {
        draft_flow::open_match(&mut Game { w: &mut self.world, r: &mut self.rules }, codes, calls, debts)
    }
    fn seat_computers(&mut self, seats: &[PlayerId]) {
        for &seat in seats {
            self.world.controller[usize::from(seat)] = CONTROLLER_COMPUTER;
        }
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
    use crate::games::moba::witness::{BOTA, MOBA};
    use crate::shell::match_view::outcome_for;
    use crate::shell::seam::{ACT_ATTACK, ACT_CAST, ORDER_MOVE, ORDER_STOP};

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const DARKNESS: &str = "night_stalker_darkness";
    const STORM_BOLT: &str = "sven_storm_bolt";
    const CAST_WAIT_TICKS: usize = 32;
    const SWING_WAIT_TICKS: usize = 96;
    const GODS_STRENGTH: &str = "sven_gods_strength";
    const FREEZING_FIELD: &str = "crystal_maiden_freezing_field";
    const FREEZING_FIELD_TICKS: u32 = 160;

    fn alive_of_team(w: &MobaEngine, team: u8) -> usize {
        (0..MAX_SEATS as u8).filter(|&p| Engine::team_of(w, p) == team).map(|p| Engine::units_of(w, p).len()).sum()
    }

    #[test]
    fn a_viewer_without_a_seat_sees_every_unit_and_gets_the_observer_panel() {
        let observer = crate::shell::match_view::OBSERVER_SEAT;
        let mut w = MobaEngine::new(load_native(IMAGE, RULES, 1024).expect("moba loads"));
        Engine::draft_heroes(&mut w, &[0, 1]);
        for _ in 0..64 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        let units: Vec<u32> = Engine::scene_units(&w).iter().map(|unit| unit.id).collect();
        assert!(units.iter().all(|&unit| Engine::is_visible(&w, observer, unit)));
        assert!(units.iter().any(|&unit| !Engine::is_visible(&w, 0, unit)), "a player does not see everything");
        let panels = Engine::take_out(&mut w).into_iter().filter(|out| matches!(out, OutEvent::Event { player: Some(player), text, .. } if *player == observer && text.contains("Observer Info"))).count();
        assert!(panels > 0);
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

    #[test]
    fn no_tree_covers_a_lane_point_and_the_top_waves_of_both_sides_meet() {
        const TILE: i32 = 65_536;
        const MEET_TICKS: u32 = 40 * 16;
        for pack in [&MOBA, &BOTA] {
            let mut w = MobaEngine::new(load_native(pack.image, pack.rules, 1024).expect("the pack loads"));
            let points: Vec<(i32, i32)> = w.world.cat.routes.iter().flat_map(|route| route.points.iter().map(|&(x, y)| (x / 1000, y / 1000))).collect();
            assert!(!points.is_empty());
            for (x, y) in points {
                assert!(w.world.grid.walkable(x, y), "{}: the lane point ({x}, {y}) cannot be walked to", pack.name);
            }
            let felled = w.world.obstacles().iter().filter(|tree| !tree.alive).count();
            assert!((1..=4).contains(&felled), "{}: {felled} trees are felled", pack.name);
            let past_the_towers = |w: &EngineWorld| (0..w.n).any(|u| w.alive[u] != 0 && w.player[u] == 1 && !w.stands_still(u) && w.pos_x[u] < 100 * TILE && w.pos_y[u] < 110 * TILE);
            assert!(!past_the_towers(&w.world));
            let arrived = (0..MEET_TICKS).any(|_| {
                Engine::tick(&mut w, &[]).expect("tick");
                past_the_towers(&w.world)
            });
            assert!(arrived, "{}: the top wave of side 1 never leaves its own towers", pack.name);
        }
    }

    #[test]
    fn a_fountain_with_more_health_than_the_state_holds_signed_shows_its_true_fraction() {
        let mut w = MobaEngine::new(load_native(IMAGE, RULES, 1024).expect("moba loads"));
        let fountain = (0..w.world.n).find(|&u| w.world.cat.name(w.world.cat.units[w.world.type_of[u] as usize].name) == "fountain").expect("a fountain");
        assert!(w.world.hp_max[fountain] < 0, "fifty thousand points wrap in the hashed state");
        let shown = |w: &MobaEngine| Engine::scene_units(w).into_iter().find(|unit| unit.id == fountain as u32).map(|unit| (unit.hp, unit.hp_max)).expect("the fountain is drawn");
        assert_eq!(shown(&w), (i32::MAX, i32::MAX));
        assert_eq!(Engine::hp_max(&w, fountain as u32), i32::MAX);
        w.world.hp[fountain] = ((w.world.hp_max[fountain] as u32) / 2) as i32;
        let (hp, most) = shown(&w);
        assert!((f64::from(hp) / f64::from(most) - 0.5).abs() < 1e-6, "{hp} of {most}");
    }

    #[test]
    fn bots_of_both_sides_buy_what_they_shop_for() {
        let mut w = MobaEngine::new(load_native(IMAGE, RULES, 1024).expect("moba loads"));
        let seats = [2u8, 7];
        for seat in seats {
            assert!(Engine::seat_hero(&mut w, seat, if seat == 2 { "axe" } else { "sven" }));
        }
        Engine::tick(&mut w, &[]).expect("tick");
        let boots = w.world.cat.item_index("boots").expect("the catalogue has boots");
        let cost = w.world.cat.items[boots].cost;
        for seat in seats {
            let empty = (0..w.world.n).filter(|&u| w.world.is_hero(u) && w.world.owner(u) == seat).all(|u| !w.world.holds(u, boots));
            assert!(empty, "seat {seat} starts without boots");
            let gold = w.world.gold(seat);
            w.world.add_resources(seat, cost - gold, 0);
        }
        let mut bots = Bots::default();
        bots.sync(&seats);
        for tick in 0..32 {
            let orders = Engine::bot_orders(&mut w, &mut bots, tick);
            Engine::tick(&mut w, &orders).expect("tick");
        }
        for seat in seats {
            let hero = (0..w.world.n).find(|&u| w.world.alive[u] != 0 && w.world.is_hero(u) && w.world.owner(u) == seat).expect("the seated hero");
            assert!(w.world.holds(hero, boots), "seat {seat} holds no boots, its gold is {}", w.world.gold(seat));
        }
    }

    fn engine_of(field: Field) -> MobaEngine {
        MobaEngine { world: field.w, rules: field.r }
    }

    fn shown(engine: &MobaEngine, unit: usize) -> SceneUnit<'_> {
        Engine::scene_units(engine).into_iter().find(|shown| shown.id as usize == unit).expect("the unit is alive")
    }

    fn duel_with_an_attack() -> (MobaEngine, usize) {
        let mut field = Field::duel();
        let (hero, foe) = (field.caster, field.foe);
        field.toughen(hero);
        field.toughen(foe);
        let (x, y) = (field.w.pos_x[foe], field.w.pos_y[foe]);
        assert!(field.w.teleport(foe, x, y), "the foe stands its ground instead of walking home");
        let mut engine = engine_of(field);
        Engine::tick(&mut engine, &[Order { player: 0, unit: hero as u32, kind: ACT_ATTACK, x: 0, y: 0, aux: foe as i32 }]).expect("tick");
        (engine, hero)
    }

    #[test]
    fn a_swing_is_shown_with_one_start_from_its_windup_to_the_end_of_its_backswing() {
        let (mut engine, hero) = duel_with_an_attack();
        let mut starts: Vec<u32> = Vec::new();
        let mut parts = [0; 2];
        for _ in 0..SWING_WAIT_TICKS {
            let (point, recover) = (engine.world.swing.point[hero], engine.world.swing.recover[hero]);
            let swing = shown(&engine, hero).swinging;
            assert_eq!(swing.is_some(), point > 0 || recover > 0, "point {point}, recover {recover}");
            if let Some(swing) = swing {
                let passed = engine.world.ticks - 1 - swing.started;
                assert_eq!(passed < swing.windup, point > 0, "{swing:?} after {passed} ticks with {point} left");
                assert!(passed < swing.windup + swing.backswing, "{swing:?} after {passed} ticks");
                parts[usize::from(point <= 0)] += 1;
                if starts.last() != Some(&swing.started) {
                    starts.push(swing.started);
                }
            }
            Engine::tick(&mut engine, &[]).expect("tick");
        }
        assert!(starts.len() >= 2 && parts[0] > 0 && parts[1] > 0, "{starts:?} {parts:?}");
        let period = jayzee_engine::status::attack_period(&engine.world, hero) as u32;
        assert!(starts.windows(2).all(|pair| pair[1] - pair[0] + 1 >= period), "{starts:?} against a period of {period}");
    }

    #[test]
    fn a_swing_left_during_its_windup_is_no_longer_shown() {
        let (mut engine, hero) = duel_with_an_attack();
        let waited = (0..SWING_WAIT_TICKS).find(|_| {
            let winding = engine.world.swing.point[hero] > 1;
            if !winding {
                Engine::tick(&mut engine, &[]).expect("tick");
            }
            winding
        });
        assert!(waited.is_some() && shown(&engine, hero).swinging.is_some());
        let (x, y) = engine.world.position(hero);
        let away = Order::new(0, hero as u32, ORDER_MOVE, x + 4 * 65_536, y);
        Engine::tick(&mut engine, &[away]).expect("tick");
        assert_eq!(shown(&engine, hero).swinging, None);
    }

    #[test]
    fn a_worn_down_creep_can_be_denied_by_its_own_side_and_a_worn_down_hero_cannot() {
        let mut field = Field::duel();
        let hero = field.caster;
        let (x, y) = field.game().position(hero);
        let creep = field.game().spawn(0, "creep", x, y).expect("a creep");
        let mut engine = engine_of(field);
        assert!(!Engine::is_deniable(&engine, 0, creep as u32), "a healthy creep is no target");
        for unit in [hero, creep] {
            engine.world.hp[unit] = engine.world.hp_max[unit] / 4;
        }
        assert!(Engine::is_deniable(&engine, 0, creep as u32));
        assert!(!Engine::is_deniable(&engine, 1, creep as u32), "the enemy attacks it, which is no deny");
        assert!(!Engine::is_deniable(&engine, 0, hero as u32));
        assert!(!Engine::is_deniable(&engine, 0, u32::MAX));
    }

    fn cast_at_once(hero: &str, ability: &str) -> (MobaEngine, usize) {
        let mut field = Field::of(hero, "axe");
        field.learn(ability, 1);
        let caster = field.caster;
        let slot = field.game().slot_of(caster, ability).expect("the hero has the ability");
        field.w.energy[caster] = 1000 * 65_536;
        let mut engine = engine_of(field);
        let order = Order::new(0, caster as u32, ACT_CAST, slot as i32, 0);
        Engine::tick(&mut engine, &[Order { aux: -1, ..order }]).expect("tick");
        (engine, caster)
    }

    #[test]
    fn a_cast_point_is_shown_until_the_spell_leaves() {
        let (mut engine, caster) = cast_at_once("sven", GODS_STRENGTH);
        let first = shown(&engine, caster).casting.expect("the cast winds up");
        assert!(!first.channelled && first.ticks > 1, "{first:?}");
        while engine.world.channel_left[caster] > 0 {
            assert_eq!(shown(&engine, caster).casting, Some(first));
            Engine::tick(&mut engine, &[]).expect("tick");
        }
        assert_eq!(shown(&engine, caster).casting, None);
        assert_eq!(engine.world.ticks - 1 - first.started, first.ticks);
    }

    #[test]
    fn a_channel_is_shown_with_its_length_until_a_stop_breaks_it() {
        let (mut engine, caster) = cast_at_once("crystal_maiden", FREEZING_FIELD);
        let first = shown(&engine, caster).casting.expect("the channel runs");
        assert_eq!((first.channelled, first.ticks), (true, FREEZING_FIELD_TICKS));
        for _ in 0..CAST_WAIT_TICKS {
            Engine::tick(&mut engine, &[]).expect("tick");
            assert_eq!(shown(&engine, caster).casting, Some(first));
        }
        Engine::tick(&mut engine, &[Order::new(0, caster as u32, ORDER_STOP, 0, 0)]).expect("tick");
        assert_eq!(shown(&engine, caster).casting, None);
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