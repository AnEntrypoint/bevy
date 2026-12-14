use super::bots::Bots;
use super::fixed;
use super::data::reader;
use super::world::EngineWorld;
use crate::shell::seam::{bot_orders_from, Engine, Order, PlayerId, Terrain, UnitView};

pub fn load_native(image: &[u8], rules: &str, max_units: usize) -> Result<EngineWorld, String> {
    let (cat, grid) = reader::parse(image).map_err(|e| format!("load: {e:?}"))?;
    let unit_names: Vec<(String, usize)> = cat.units.iter().enumerate().map(|(i, u)| (cat.name(u.name).to_owned(), i)).collect();
    let unit_count = cat.units.len();
    let mut w = EngineWorld::new(max_units, grid, cat);
    super::load::place_units(&mut w)?;
    let lookup = |name: &str| unit_names.iter().find(|(n, _)| n == name).map(|(_, i)| *i);
    if !w.attributed.load(&lookup, unit_count, rules) {
        return Err("the rules text is refused".to_owned());
    }
    w.spell.heavy_hit_min = w.attributed.named.get("heavy_hit_min").map_or(i32::MAX, |&v| super::fixed::from_int(v));
    Ok(w)
}

pub fn apply_replay_command(w: &mut EngineWorld, tokens: &[String]) -> Result<(), String> {
    let line = tokens.join(" ");
    let command = super::replay_commands::decode_command_line(&line).ok_or_else(|| format!("unsupported replay command {line}"))?;
    command.apply(w);
    Ok(())
}

impl Engine for EngineWorld {
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String> {
        self.tick_orders(accepted)
    }

    fn tick_number(&self) -> u32 {
        self.ticks
    }

    fn hash(&self) -> u64 {
        self.state_hash()
    }

    fn owner_of(&self, unit: u32) -> Option<PlayerId> {
        self.player.get(unit as usize).copied()
    }

    fn order_of(&self, unit: u32) -> Option<crate::shell::seam::OrderState> {
        let i = unit as usize;
        if i >= self.n {
            return None;
        }
        Some(crate::shell::seam::OrderState {
            kind: self.order_kind[i],
            tx: fixed::to_int(self.tgt_x[i]),
            ty: fixed::to_int(self.tgt_y[i]),
            routed: self.routed[i] != 0,
            attacking: self.attack_order[i] >= 0,
            blocked: self.blocked[i] != 0,
        })
    }

    fn seat_hero(&mut self, seat: PlayerId, hero: &str) -> bool {
        let mut hooks = crate::engine::native_hooks::NativeHooks;
        crate::engine::draft::seat_pick(self, &mut hooks, seat, hero).is_some()
    }

    fn draft_heroes(&mut self, seats: &[PlayerId]) {
        let mut hooks = crate::engine::native_hooks::NativeHooks;
        let mut taken: Vec<&'static str> = Vec::new();
        for &seat in seats {
            let Some(hero) = crate::engine::draft::random_free_hero(self, &taken) else { break };
            taken.push(hero);
            crate::engine::draft::seat_pick(self, &mut hooks, seat, hero);
        }
    }

    fn hp_max(&self, unit: u32) -> i32 {
        self.hp_max.get(unit as usize).copied().unwrap_or(0)
    }

    fn is_structure(&self, unit: u32) -> bool {
        crate::engine::combat::strike::is_structure(self, unit as usize)
    }

    fn is_mobile(&self, unit: u32) -> bool {
        let i = unit as usize;
        i < self.n && self.speed[i] > 0 && !crate::engine::combat::strike::is_structure(self, i)
    }

    fn terrain(&self) -> Terrain {
        Terrain { w: self.grid.w, h: self.grid.h, flags: self.grid.flags.clone(), heights: self.grid.heights.clone(), tiles: self.grid.tiles.clone(), height_step: self.grid.height_step }
    }

    fn view(&self, player: PlayerId) -> Vec<UnitView> {
        self.unit_views(player)
    }

    fn units_of(&self, player: PlayerId) -> Vec<u32> {
        (0..self.n)
            .filter(|&i| self.alive[i] != 0 && self.player[i] == player)
            .map(|i| i as u32)
            .collect()
    }

    fn bot_orders(&mut self, bots: &mut Bots, ticks: u32) -> Vec<Order> {
        bot_orders_from(self, bots, ticks)
    }
}

#[cfg(test)]
mod production_spawn {
    use super::load_native;

    const PRODUCTION: &[u8] = include_bytes!("../../testdata/production-routes/production-routes.osdt");
    const PRODUCTION_RULES: &str = include_str!("../../testdata/production-routes/attr_rules.txt");

    #[test]
    fn the_first_production_spawn_is_on_a_blocked_cell_so_both_sides_refuse_it() {
        let w = load_native(PRODUCTION, PRODUCTION_RULES, 1024).expect("the production image loads");
        let (cx, cy) = (4usize, 6usize);
        assert!(!w.grid.walkable(cx as i32, cy as i32), "cell ({cx},{cy}) carries the image's blocked flag");
        assert!(w.cat.units.get(5).is_some_and(|def| !def.is_air()), "kind 5 is a ground unit");
    }
}
