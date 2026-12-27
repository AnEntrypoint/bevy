use super::api_units::shown_health;
use super::bots::Bots;
use super::fixed;
use super::data::reader;
use super::data::types::{DEFAULT_FACING_DEG, FULL_CIRCLE_DEG};
use super::world::EngineWorld;
use crate::seam::{bot_orders_from, Engine, Order, PlayerId, SceneUnit, Terrain, UnitView};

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

    fn order_of(&self, unit: u32) -> Option<crate::seam::OrderState> {
        let i = unit as usize;
        if i >= self.n {
            return None;
        }
        Some(crate::seam::OrderState {
            kind: self.order_kind[i],
            tx: fixed::to_int(self.tgt_x[i]),
            ty: fixed::to_int(self.tgt_y[i]),
            routed: self.routed[i] != 0,
            attacking: self.attack_order[i] >= 0,
            blocked: self.blocked[i] != 0,
        })
    }

    fn seat_hero(&mut self, seat: PlayerId, hero: &str) -> bool {
        let mut hooks = crate::native_hooks::NativeHooks;
        crate::draft::seat_pick(self, &mut hooks, seat, hero).is_some()
    }

    fn roster(&self) -> &'static crate::draft_data::Roster {
        crate::draft_data::Roster::of(&self.cat)
    }

    fn draft_heroes(&mut self, seats: &[PlayerId]) {
        let mut hooks = crate::native_hooks::NativeHooks;
        let mut taken: Vec<&'static str> = Vec::new();
        for &seat in seats {
            let Some(hero) = crate::draft::random_free_hero(self, &taken) else { break };
            taken.push(hero);
            crate::draft::seat_pick(self, &mut hooks, seat, hero);
        }
    }

    fn is_visible(&self, seat: PlayerId, unit: u32) -> bool {
        let i = unit as usize;
        i < self.n && crate::native_hooks::visible_to(self, seat, i)
    }

    fn is_deniable(&self, seat: PlayerId, unit: u32) -> bool {
        crate::combat::targeting::deniable_by(self, seat, unit as usize)
    }

    fn hp_max(&self, unit: u32) -> i32 {
        self.hp_max.get(unit as usize).map_or(0, |&most| shown_health(0, most).1)
    }

    fn is_structure(&self, unit: u32) -> bool {
        crate::combat::strike::is_structure(self, unit as usize)
    }

    fn is_mobile(&self, unit: u32) -> bool {
        let i = unit as usize;
        i < self.n && self.speed[i] > 0 && !crate::combat::strike::is_structure(self, i)
    }

    fn map_size(&self) -> (usize, usize) {
        (self.grid.w, self.grid.h)
    }

    fn cell_flags(&self) -> &[u8] {
        &self.grid.flags
    }

    fn terrain(&self) -> Terrain {
        Terrain { w: self.grid.w, h: self.grid.h, flags: self.grid.flags.clone(), heights: self.grid.heights.clone(), tiles: self.grid.tiles.clone(), height_step: self.grid.height_step }
    }

    fn scene_units(&self) -> Vec<SceneUnit<'_>> {
        (0..self.n)
            .filter(|&i| self.alive[i] != 0)
            .map(|i| (i, shown_health(self.hp[i], self.hp_max[i])))
            .map(|(i, (hp, hp_max))| SceneUnit {
                id: i as u32,
                x: self.pos_x[i] as f32 / fixed::ONE as f32,
                y: self.pos_y[i] as f32 / fixed::ONE as f32,
                heading: self.shown_heading(i),
                owner: self.player[i],
                hp,
                hp_max,
                scale: f32::from(self.unit_scale(i)) / 100.0,
                model: usize::try_from(self.type_of[i]).ok().and_then(|kind| self.cat.units.get(kind)).map_or("", |def| self.cat.name(def.model)),
                swinging: crate::combat::swing::under_way(self, i),
                casting: self.cast_under_way(i),
            })
            .collect()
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

impl EngineWorld {
    fn shown_heading(&self, i: usize) -> Option<f32> {
        if crate::combat::strike::is_structure(self, i) {
            let facing = self.cat.placements.get(i).map_or(DEFAULT_FACING_DEG, |p| p.facing);
            return Some(f32::from((FULL_CIRCLE_DEG - facing) % FULL_CIRCLE_DEG).to_radians());
        }
        (self.turn_step[i] != 0).then(|| self.heading[i] as f32 / super::facing::FULL_TURN as f32 * std::f32::consts::TAU)
    }
}

#[cfg(test)]
mod structure_facing {
    use super::load_native;
    use crate::seam::Engine;

    const MOBA: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const MOBA_RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");

    #[test]
    fn placed_buildings_report_the_facing_of_the_map() {
        let w = load_native(MOBA, MOBA_RULES, 1024).expect("the moba image loads");
        let units = Engine::scene_units(&w);
        let degrees_at = |x: f32, y: f32| {
            let unit = units.iter().find(|u| (u.x - x).abs() < 0.1 && (u.y - y).abs() < 0.1).expect("a building stands there");
            unit.heading.expect("a building has a heading").to_degrees().round() as i32
        };
        assert_eq!(degrees_at(67.5, 138.5), 270, "the top lane tower faces north");
        assert_eq!(degrees_at(139.5, 191.5), 315, "the middle lane tower faces north east");
        assert_eq!(degrees_at(245.0, 86.156), 140, "the frozen throne faces 220");
        assert_eq!(degrees_at(76.0, 257.0), 90, "a building without a facing faces south");
    }
}

#[cfg(test)]
mod production_spawn {
    use super::load_native;

    const PRODUCTION: &[u8] = include_bytes!("../../../testdata/production-routes/production-routes.osdt");
    const PRODUCTION_RULES: &str = include_str!("../../../testdata/production-routes/attr_rules.txt");

    #[test]
    fn the_first_production_spawn_is_on_a_blocked_cell_so_both_sides_refuse_it() {
        let w = load_native(PRODUCTION, PRODUCTION_RULES, 1024).expect("the production image loads");
        let (cx, cy) = (4usize, 6usize);
        assert!(!w.grid.walkable(cx as i32, cy as i32), "cell ({cx},{cy}) carries the image's blocked flag");
        assert!(w.cat.units.get(5).is_some_and(|def| !def.is_air()), "kind 5 is a ground unit");
    }
}
