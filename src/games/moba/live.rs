use super::rules::MobaRules;
use crate::engine::bots::{Bots, BotWorld};
use crate::engine::world::EngineWorld;
use crate::shell::seam::{Engine, Order, OrderState, PlayerId, Terrain, UnitView, MAX_SEATS};

pub struct MobaEngine {
    pub world: EngineWorld,
    pub rules: MobaRules,
}

impl MobaEngine {
    pub fn new(world: EngineWorld) -> Self {
        Self { world, rules: MobaRules::default() }
    }
}

impl Engine for MobaEngine {
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String> {
        Engine::tick(&mut self.world, accepted)?;
        self.rules.on_tick(&mut self.world);
        Ok(())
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
    fn view(&self, player: PlayerId) -> Vec<UnitView> {
        Engine::view(&self.world, player)
    }
    fn units_of(&self, player: PlayerId) -> Vec<u32> {
        Engine::units_of(&self.world, player)
    }
    fn bot_orders(&mut self, bots: &mut Bots, ticks: u32) -> Vec<Order> {
        Engine::bot_orders(&mut self.world, bots, ticks)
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
    fn seat_hero(&mut self, seat: PlayerId, hero: &str) -> bool {
        Engine::seat_hero(&mut self.world, seat, hero)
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
    use crate::engine::adapter::load_native;
    use crate::shell::match_view::outcome_for;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");

    fn alive_of_team(w: &MobaEngine, team: u8) -> usize {
        (0..MAX_SEATS as u8).filter(|&p| Engine::team_of(w, p) == team).map(|p| Engine::units_of(w, p).len()).sum()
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
